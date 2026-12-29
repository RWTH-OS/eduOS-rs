mod address;
pub mod paging;
pub mod physicalmem;

pub use self::address::{PhysAddr, VirtAddr};
use crate::consts::INTERRUPT_STACK_SIZE;
use crate::scheduler::task::Stack;

/// Start address of the RAM on QEMU's `virt` machine.
pub(crate) const RAM_START: usize = 0x8000_0000;

/// Size of the RAM, has to match QEMU's option `-m` (see `.cargo/config.toml`).
const RAM_SIZE: usize = 256 * 1024 * 1024;

#[allow(dead_code)]
#[derive(Copy, Clone)]
pub(crate) struct BootStack {
	start: VirtAddr,
	end: VirtAddr,
	ist_start: VirtAddr,
	ist_end: VirtAddr,
}

impl BootStack {
	pub const fn new(
		start: VirtAddr,
		end: VirtAddr,
		ist_start: VirtAddr,
		ist_end: VirtAddr,
	) -> Self {
		Self {
			start,
			end,
			ist_start,
			ist_end,
		}
	}
}

impl Stack for BootStack {
	fn top(&self) -> VirtAddr {
		self.end - 16u64
	}

	fn bottom(&self) -> VirtAddr {
		self.start
	}

	fn interrupt_top(&self) -> VirtAddr {
		self.ist_end - 16u64
	}

	fn interrupt_bottom(&self) -> VirtAddr {
		self.ist_start
	}
}

#[repr(C, align(64))]
pub(crate) struct Aligned<T>(T);

impl<T> Aligned<T> {
	/// Constructor.
	pub const fn new(t: T) -> Self {
		Self(t)
	}
}

pub(crate) const BOOT_STACK_SIZE: usize = 0x16000;
#[link_section = ".data"]
pub(crate) static mut BOOT_STACK: Aligned<[u8; BOOT_STACK_SIZE]> =
	Aligned::new([0; BOOT_STACK_SIZE]);
#[link_section = ".data"]
pub(crate) static mut BOOT_IST_STACK: Aligned<[u8; INTERRUPT_STACK_SIZE]> =
	Aligned::new([0; INTERRUPT_STACK_SIZE]);

pub(crate) fn get_boot_stack() -> BootStack {
	unsafe {
		BootStack::new(
			VirtAddr::from(BOOT_STACK.0.as_ptr() as usize),
			VirtAddr::from(BOOT_STACK.0.as_ptr() as usize + BOOT_STACK_SIZE),
			VirtAddr::from(BOOT_IST_STACK.0.as_ptr() as usize),
			VirtAddr::from(BOOT_IST_STACK.0.as_ptr() as usize + INTERRUPT_STACK_SIZE),
		)
	}
}

pub(crate) fn get_memory_size() -> usize {
	RAM_SIZE
}

pub(crate) fn init() {
	physicalmem::init();
	paging::init();
}
