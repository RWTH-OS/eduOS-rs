//! Paging for RISC-V 64 (Sv39)
//!
//! Sv39 translates 39-bit virtual addresses with three levels of page tables.
//! An entry at any level may be a leaf: it maps a 4 KiB page at level 0, a
//! 2 MiB page at level 1 and a 1 GiB page at level 2 (the root table).
//!
//! The kernel maps the devices and the RAM one-to-one with two 1 GiB pages.
//! Consequently, a physical address is also a valid pointer and the page tables
//! are accessible without the recursive mapping that is used on x86_64. (A
//! recursive mapping is not possible on RISC-V, because an entry is either a
//! leaf or a pointer to the next table, but never both.)

use crate::arch::riscv64::mm::{physicalmem, PhysAddr, VirtAddr, RAM_START};
use crate::consts::*;
use crate::logging::*;
use crate::scheduler;
use crate::scheduler::DisabledPreemption;
use core::arch::asm;
use core::ptr::{copy_nonoverlapping, write_bytes};

/// Number of page table levels (Sv39: 3, Sv48: 4)
const LEVELS: usize = 3;

/// Field MODE of the register `satp` (Sv39: 8, Sv48: 9)
const SATP_MODE: u64 = 8 << 60;

/// Number of offset bits of a virtual address for a 4 KiB page.
const PAGE_BITS: usize = 12;

/// Number of bits of the index in each table.
const PAGE_MAP_BITS: usize = 9;

/// A mask where PAGE_MAP_BITS are set to calculate a table index.
const PAGE_MAP_MASK: usize = 0x1FF;

/// Position of the physical page number in a page table entry.
const PPN_SHIFT: usize = 10;

/// `sstatus.SUM`: allow S-mode to access pages which belong to the user space.
const SSTATUS_SUM: usize = 1 << 18;

/// Initial stack pointer of a user task. The stack grows downwards.
pub(crate) const USER_STACK_TOP: VirtAddr = VirtAddr(USER_ENTRY.as_u64() + 0x400000);

/// Maximum size of the stack of a user task.
const USER_STACK_SIZE: u64 = 64 * 1024;

bitflags! {
	/// Possible flags for a page table entry
	///
	/// See "Sv39: Page-Based 39-bit Virtual-Memory System" in the RISC-V
	/// Privileged Architecture.
	#[derive(Debug, Copy, Clone)]
	pub struct PageTableEntryFlags: u64 {
		/// Set if this entry is valid.
		const VALID = 1 << 0;

		/// Set if the page is readable. If READ, WRITE and EXECUTE are zero, the
		/// entry points to the next level of the page table.
		const READ = 1 << 1;

		/// Set if the page is writable (only allowed in combination with READ).
		const WRITE = 1 << 2;

		/// Set if the page is executable.
		const EXECUTE = 1 << 3;

		/// Set if the page is accessible from U-mode. S-mode never executes
		/// code from such a page.
		const USER = 1 << 4;

		/// Set if the mapping is part of all address spaces.
		const GLOBAL = 1 << 5;

		/// Set if the page has been accessed. Depending on the processor, an
		/// access to a page without this flag raises a page fault.
		const ACCESSED = 1 << 6;

		/// Set if the page has been written. Same behavior as ACCESSED.
		const DIRTY = 1 << 7;

		/// Ignored by the hardware (field RSW): the page frame belongs to the
		/// user space and has to be released together with it.
		const OWNED = 1 << 8;
	}
}

/// An entry of a page table
#[derive(Clone, Copy)]
#[repr(transparent)]
struct PageTableEntry(u64);

impl PageTableEntry {
	/// An unused entry
	const UNUSED: PageTableEntry = PageTableEntry(0);

	/// Create an entry, which points to the next level of the page table.
	fn table(physical_address: PhysAddr) -> Self {
		// The flags ACCESSED, DIRTY and USER are reserved for such an entry.
		Self::new(physical_address, PageTableEntryFlags::empty())
	}

	/// Create an entry, which maps a page. VALID, ACCESSED and DIRTY are set
	/// automatically.
	fn page(physical_address: PhysAddr, flags: PageTableEntryFlags) -> Self {
		Self::new(
			physical_address,
			flags | PageTableEntryFlags::ACCESSED | PageTableEntryFlags::DIRTY,
		)
	}

	fn new(physical_address: PhysAddr, flags: PageTableEntryFlags) -> Self {
		assert!(
			physical_address & (BasePageSize::SIZE as u64 - 1) == 0,
			"Physical address is not on a 4 KiB page boundary (physical_address = {:#X})",
			physical_address
		);

		Self(
			((physical_address.as_u64() >> PAGE_BITS) << PPN_SHIFT)
				| (flags | PageTableEntryFlags::VALID).bits(),
		)
	}

	/// Return the stored physical address.
	fn address(&self) -> PhysAddr {
		PhysAddr((self.0 >> PPN_SHIFT) << PAGE_BITS)
	}

	fn flags(&self) -> PageTableEntryFlags {
		PageTableEntryFlags::from_bits_truncate(self.0)
	}

	fn is_present(&self) -> bool {
		self.flags().contains(PageTableEntryFlags::VALID)
	}

	/// Returns whether this entry maps a page (and doesn't point to a table).
	fn is_page(&self) -> bool {
		self.flags().intersects(
			PageTableEntryFlags::READ | PageTableEntryFlags::WRITE | PageTableEntryFlags::EXECUTE,
		)
	}
}

/// A page table, the layout is the same on all levels
#[repr(C, align(4096))]
struct PageTable {
	entries: [PageTableEntry; 1 << PAGE_MAP_BITS],
}

/// A generic interface to support all possible page sizes.
pub(crate) trait PageSize: Copy {
	/// The page size in bytes.
	const SIZE: usize;
}

/// A 4 KiB page
#[derive(Clone, Copy)]
pub(crate) enum BasePageSize {}
impl PageSize for BasePageSize {
	const SIZE: usize = 0x1000;
}

/// Root page table of the kernel, which is used by all kernel tasks
static mut ROOT_PAGE_TABLE: PageTable = PageTable {
	entries: [PageTableEntry::UNUSED; 1 << PAGE_MAP_BITS],
};

pub(crate) fn get_kernel_root_page_table() -> PhysAddr {
	PhysAddr::from(&raw const ROOT_PAGE_TABLE as usize)
}

/// Returns the index of `virtual_address` in a table of the given level.
const fn table_index(virtual_address: VirtAddr, level: usize) -> usize {
	(virtual_address.as_usize() >> PAGE_BITS >> (level * PAGE_MAP_BITS)) & PAGE_MAP_MASK
}

/// Flush the whole TLB. It also guarantees that the processor sees all
/// previous changes of the page tables.
#[inline(always)]
fn flush_tlb() {
	unsafe {
		asm!("sfence.vma", options(nostack));
	}
}

/// Switch to the address space, which is described by the given root table.
fn activate(root: PhysAddr) {
	// Writing `satp` is not ordered with previous changes of the page tables.
	flush_tlb();
	unsafe {
		asm!("csrw satp, {}", in(reg) SATP_MODE | (root.as_u64() >> PAGE_BITS), options(nostack));
	}
	// We don't use address-space identifiers => remove the old translations.
	flush_tlb();
}

/// Switch to the address space of the current task, called by `switch`.
pub(crate) extern "C" fn activate_current_address_space() {
	activate(scheduler::get_root_page_table());
}

/// Returns the entry for the 4 KiB page at `virtual_address`. Missing tables
/// are created on the way down from the root table.
fn get_page_table_entry(root: PhysAddr, virtual_address: VirtAddr) -> &'static mut PageTableEntry {
	let mut table = root.as_mut_ptr::<PageTable>();

	for level in (1..LEVELS).rev() {
		let entry = unsafe { &mut (*table).entries[table_index(virtual_address, level)] };

		if !entry.is_present() {
			let frame = physicalmem::allocate(BasePageSize::SIZE);
			unsafe {
				write_bytes(frame.as_mut_ptr::<u8>(), 0x00, BasePageSize::SIZE);
			}
			*entry = PageTableEntry::table(frame);
		}

		assert!(
			!entry.is_page(),
			"{:#X} is already part of a huge page",
			virtual_address
		);
		table = entry.address().as_mut_ptr();
	}

	unsafe { &mut (*table).entries[table_index(virtual_address, 0)] }
}

/// Map `count` contiguous 4 KiB pages into the address space of the current task.
fn map(
	virtual_address: VirtAddr,
	physical_address: PhysAddr,
	count: usize,
	flags: PageTableEntryFlags,
) {
	debug!(
		"Mapping virtual address {:#X} to physical address {:#X} ({} pages)",
		virtual_address, physical_address, count
	);

	let root = scheduler::get_root_page_table();
	for offset in (0..count).map(|i| i * BasePageSize::SIZE) {
		*get_page_table_entry(root, virtual_address + offset) =
			PageTableEntry::page(physical_address + offset, flags);
	}

	flush_tlb();
}

/// Try to solve a page fault, returns false if the access was not allowed.
pub(crate) fn handle_page_fault(virtual_address: VirtAddr) -> bool {
	// do we have to create the user-space stack?
	if virtual_address < USER_STACK_TOP - USER_STACK_SIZE || virtual_address >= USER_STACK_TOP {
		return false;
	}

	let virtual_address =
		VirtAddr::from(align_down!(virtual_address.as_usize(), BasePageSize::SIZE));
	if get_page_table_entry(scheduler::get_root_page_table(), virtual_address).is_present() {
		// The page exists, e.g. the task tries to execute code on its stack.
		return false;
	}

	// Ok, user space want to have memory
	let physical_address = physicalmem::allocate(BasePageSize::SIZE);
	unsafe {
		// clear new page
		write_bytes(
			physical_address.as_mut_ptr::<u8>(),
			0x00,
			BasePageSize::SIZE,
		);
	}

	map(
		virtual_address,
		physical_address,
		1,
		PageTableEntryFlags::READ
			| PageTableEntryFlags::WRITE
			| PageTableEntryFlags::USER
			| PageTableEntryFlags::OWNED,
	);

	true
}

/// Map the code of the user task at `USER_ENTRY`.
pub fn map_usr_entry(func: extern "C" fn()) {
	let _preemption = DisabledPreemption::new();
	let addr = align_down!((func as *const ()) as usize, BasePageSize::SIZE);

	// The kernel is identity-mapped => `addr` is also the physical address.
	// The page frames are part of the kernel image => don't set the flag OWNED.
	map(
		USER_ENTRY,
		PhysAddr::from(addr),
		2,
		PageTableEntryFlags::READ | PageTableEntryFlags::EXECUTE | PageTableEntryFlags::USER,
	);
}

/// Release all page frames and page tables which are reachable from `table`
/// and belong to the user space. The 1 GiB pages of the kernel are neither
/// tables nor marked as OWNED and stay untouched.
fn drop_table(table: &mut PageTable) {
	for entry in table.entries.iter_mut().filter(|entry| entry.is_present()) {
		if !entry.is_page() {
			drop_table(unsafe { &mut *entry.address().as_mut_ptr::<PageTable>() });
		} else if !entry.flags().contains(PageTableEntryFlags::OWNED) {
			continue;
		}

		debug!("Free page frame at 0x{:x}", entry.address());
		physicalmem::deallocate(entry.address(), BasePageSize::SIZE);
		*entry = PageTableEntry::UNUSED;
	}
}

/// Release the user space of the current task. The root table is still in use
/// and will be released together with the task.
pub(crate) fn drop_user_space() {
	let root = scheduler::get_root_page_table();

	drop_table(unsafe { &mut *root.as_mut_ptr::<PageTable>() });
	flush_tlb();
}

// just an workaround to explaine the difference between
// kernel and user space
pub fn create_usr_pgd() -> PhysAddr {
	let _preemption = DisabledPreemption::new();

	debug!("Create 1st level page table for the user-level task");

	let root = physicalmem::allocate(BasePageSize::SIZE);
	unsafe {
		// The kernel has to be part of every address space. Its pages don't
		// have the flag USER => no access from U-mode.
		copy_nonoverlapping(&raw const ROOT_PAGE_TABLE, root.as_mut_ptr(), 1);
	}

	scheduler::set_root_page_table(root);

	// switch to the new address space
	activate(root);

	root
}

pub(crate) fn init() {
	let device = PageTableEntryFlags::READ | PageTableEntryFlags::WRITE;
	let kernel = device | PageTableEntryFlags::EXECUTE;

	unsafe {
		// 1 GiB page at 0x0: memory-mapped devices (UART, test finisher)
		ROOT_PAGE_TABLE.entries[0] =
			PageTableEntry::page(PhysAddr::zero(), device | PageTableEntryFlags::GLOBAL);

		// 1 GiB page at 0x8000_0000: RAM
		ROOT_PAGE_TABLE.entries[table_index(VirtAddr(RAM_START as u64), LEVELS - 1)] =
			PageTableEntry::page(
				PhysAddr::from(RAM_START),
				kernel | PageTableEntryFlags::GLOBAL,
			);

		// System calls have to access buffers of the user space.
		asm!("csrs sstatus, {}", in(reg) SSTATUS_SUM, options(nostack));
	}

	activate(get_kernel_root_page_table());
}
