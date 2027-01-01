// eduOS supports x86_64 and riscv64.

// Implementations for x86_64.
#[cfg(target_arch = "x86_64")]
pub mod x86;

// Implementations for riscv64.
#[cfg(target_arch = "riscv64")]
pub mod riscv64;

// Export our platform-specific modules.
#[cfg(target_arch = "x86_64")]
pub(crate) use self::x86::kernel::{init, processor, register_task, switch::switch};

#[cfg(target_arch = "riscv64")]
pub(crate) use self::riscv64::kernel::{init, processor, register_task, switch::switch};

#[cfg(target_arch = "x86_64")]
pub use self::x86::kernel::{irq, jump_to_user_land};

#[cfg(target_arch = "riscv64")]
pub use self::riscv64::kernel::{irq, jump_to_user_land};

#[cfg(all(target_arch = "x86_64", feature = "vga"))]
pub(crate) use self::x86::kernel::vga;

#[cfg(all(target_arch = "x86_64", not(feature = "vga")))]
pub(crate) use self::x86::kernel::serial;

#[cfg(target_arch = "riscv64")]
pub(crate) use self::riscv64::kernel::serial;

// Export our platform-specific modules.
#[cfg(target_arch = "x86_64")]
pub(crate) use self::x86::mm;

#[cfg(target_arch = "riscv64")]
pub(crate) use self::riscv64::mm;

// Export our platform-specific modules.
#[cfg(target_arch = "x86_64")]
pub(crate) use self::x86::mm::paging::{
	drop_user_space, get_kernel_root_page_table, BasePageSize, PageSize,
};

#[cfg(target_arch = "riscv64")]
pub(crate) use self::riscv64::mm::paging::{
	drop_user_space, get_kernel_root_page_table, BasePageSize, PageSize,
};

// Create the address space of a user-level task
#[cfg(target_arch = "x86_64")]
pub use self::x86::mm::paging::{create_usr_pgd, map_usr_entry};

#[cfg(target_arch = "riscv64")]
pub use self::riscv64::mm::paging::{create_usr_pgd, map_usr_entry};
