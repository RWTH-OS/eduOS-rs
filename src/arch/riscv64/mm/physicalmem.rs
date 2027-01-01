//! Allocator for physical page frames

use crate::arch::riscv64::mm::paging::{BasePageSize, PageSize};
use crate::arch::riscv64::mm::{get_memory_size, PhysAddr, RAM_START};
use crate::logging::*;
use crate::mm::freelist::{FreeList, FreeListEntry};
use crate::scheduler::DisabledPreemption;

extern "C" {
	/// First address behind the kernel image and its boot stack, see `link.ld`.
	static kernel_end: u8;
}

static mut PHYSICAL_FREE_LIST: FreeList<PhysAddr> = FreeList::new();

pub(crate) fn init() {
	// There is no bootloader which provides a memory map: everything between
	// the kernel image and the end of the RAM is free.
	let start = align_up!(&raw const kernel_end as usize, BasePageSize::SIZE);
	let end = RAM_START + get_memory_size();
	let entry = FreeListEntry::new(PhysAddr::from(start), PhysAddr::from(end));

	debug!(
		"Add free physical regions 0x{:x} - 0x{:x}",
		entry.start, entry.end
	);

	unsafe {
		PHYSICAL_FREE_LIST.list.push_back(entry);
	}
}

pub fn allocate(size: usize) -> PhysAddr {
	assert!(size > 0);
	assert!(
		size % BasePageSize::SIZE == 0,
		"Size {:#X} is not a multiple of {:#X}",
		size,
		BasePageSize::SIZE
	);

	let _preemption = DisabledPreemption::new();
	let result = unsafe { PHYSICAL_FREE_LIST.allocate(size, None) };
	assert!(
		result.is_ok(),
		"Could not allocate {:#X} bytes of physical memory",
		size
	);
	result.unwrap()
}

pub fn deallocate(physical_address: PhysAddr, size: usize) {
	assert!(size > 0);
	assert!(
		size % BasePageSize::SIZE == 0,
		"Size {:#X} is not a multiple of {:#X}",
		size,
		BasePageSize::SIZE
	);

	let _preemption = DisabledPreemption::new();
	unsafe {
		PHYSICAL_FREE_LIST.deallocate(physical_address, size);
	}
}
