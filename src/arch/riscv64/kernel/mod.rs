pub mod irq;
pub(crate) mod processor;
pub(crate) mod serial;
pub(crate) mod start;
pub(crate) mod switch;
pub(crate) mod task;
pub mod timer;

use crate::arch::riscv64::mm::paging::{BasePageSize, PageSize, USER_STACK_TOP};
use crate::consts::USER_ENTRY;
use crate::scheduler;
use core::arch::asm;

/// Initialize the architecture specific interrupt infrastructure.
///
/// This installs the trap vector and starts the periodic Sstc timer that
/// drives the preemptive scheduler. Interrupts stay globally masked
/// (`sstatus.SIE` is cleared at reset) until the kernel explicitly enables them
/// via `irq::irq_enable`.
pub(crate) fn init() {
	irq::init();
	timer::init();
}

/// Allow U-mode to access the whole address space.
///
/// Without a Physical Memory Protection entry, U-mode (and S-mode) accesses are
/// denied by default, so a user task could not even fetch its first instruction.
/// As there is no paging yet, we grant U-mode read/write/execute access to the
/// entire address space via a single Top-Of-Range PMP entry.
// fn setup_pmp() {
// 	unsafe {
// 		asm!(
// 			"csrw pmpaddr0, {addr}",
// 			"csrw pmpcfg0, {cfg}",
// 			addr = in(reg) usize::MAX,
// 			cfg = in(reg) 0x0f_usize, // A = TOR, R | W | X
// 			options(nostack, nomem),
// 		);
// 	}
// }

/// Architectures with a hardware task register load it here. RISC-V dispatches
/// traps through `stvec` and needs no such registration.
pub fn register_task() {}

/// Helper function to jump into the user space (privilege mode U).
///
/// The user task runs in its own address space: its code is mapped at
/// `USER_ENTRY` and its stack is created by the page fault handler. On a trap
/// (system call via `ecall`, interrupt or page fault) `trap_entry` switches to
/// the kernel stack of the task, whose address is stored in `sscratch`.
///
/// # Safety
///
/// `func` must be a valid entry point for the user task, which is already
/// mapped with `map_usr_entry`.
pub unsafe fn jump_to_user_land(func: extern "C" fn()) -> ! {
	// A trap would overwrite `sepc` and SPP and expects `sscratch` to be zero
	// as long as the kernel is running => no interrupts until `sret`.
	irq::irq_disable();

	let kernel_stack = scheduler::get_current_interrupt_stack().as_usize();
	let entry = USER_ENTRY.as_usize() | (func as usize & (BasePageSize::SIZE - 1));

	// sstatus.SPP (bit 8) selects the privilege mode `sret` returns to;
	// clearing it selects U-mode. sstatus.SPIE (bit 5) is restored into SIE.
	unsafe {
		asm!(
			"csrc sstatus, {spp}",   // SPP = 0 => U-mode
			"csrs sstatus, {spie}",  // SPIE = 1
			"csrw sepc, {entry}",
			"csrw sscratch, {kernel_stack}",
			"mv sp, {user_stack}",
			"sret",
			//mpp = in(reg) 0b11usize << 11,
			//mpie = in(reg) 1usize << 7,
			spp = in(reg) 1usize << 8,
			spie = in(reg) 1usize << 5,
			entry = in(reg) entry,
			kernel_stack = in(reg) kernel_stack,
			user_stack = in(reg) USER_STACK_TOP.as_usize(),
			options(noreturn),
		);
	}
}

/// System call wrappers. The system-call number is passed in `a7`, the
/// arguments in `a0`-`a5`, and the result is returned in `a0`. The kernel side
/// is implemented in `irq::handle_trap` (the `ecall` exception from U-mode).
#[inline(always)]
pub fn syscall0(arg0: u64) -> u64 {
	let ret: u64;
	unsafe {
		asm!("ecall", in("a7") arg0, lateout("a0") ret, options(nostack));
	}
	ret
}

#[inline(always)]
pub fn syscall1(arg0: u64, arg1: u64) -> u64 {
	let ret: u64;
	unsafe {
		asm!("ecall", in("a7") arg0, inlateout("a0") arg1 => ret, options(nostack));
	}
	ret
}

#[inline(always)]
pub fn syscall2(arg0: u64, arg1: u64, arg2: u64) -> u64 {
	let ret: u64;
	unsafe {
		asm!("ecall", in("a7") arg0, inlateout("a0") arg1 => ret, in("a1") arg2, options(nostack));
	}
	ret
}

#[inline(always)]
pub fn syscall3(arg0: u64, arg1: u64, arg2: u64, arg3: u64) -> u64 {
	let ret: u64;
	unsafe {
		asm!(
			"ecall",
			in("a7") arg0,
			inlateout("a0") arg1 => ret,
			in("a1") arg2,
			in("a2") arg3,
			options(nostack),
		);
	}
	ret
}

#[macro_export]
macro_rules! syscall {
	($arg0:expr) => {
		$crate::arch::riscv64::kernel::syscall0($arg0 as u64)
	};

	($arg0:expr, $arg1:expr) => {
		$crate::arch::riscv64::kernel::syscall1($arg0 as u64, $arg1 as u64)
	};

	($arg0:expr, $arg1:expr, $arg2:expr) => {
		$crate::arch::riscv64::kernel::syscall2($arg0 as u64, $arg1 as u64, $arg2 as u64)
	};

	($arg0:expr, $arg1:expr, $arg2:expr, $arg3:expr) => {
		$crate::arch::riscv64::kernel::syscall3(
			$arg0 as u64,
			$arg1 as u64,
			$arg2 as u64,
			$arg3 as u64,
		)
	};
}
