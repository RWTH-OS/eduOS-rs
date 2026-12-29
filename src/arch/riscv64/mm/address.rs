//! Physical and virtual addresses
//!
//! Both types offer the subset of the interface of `PAddr` and `VAddr` (crate
//! `x86`) that the architecture-independent code relies on.

use core::fmt;
use core::ops::{Add, AddAssign, BitAnd, Sub};

macro_rules! address_type {
	($(#[$doc:meta])* $name:ident) => {
		$(#[$doc])*
		#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
		#[repr(transparent)]
		pub struct $name(pub u64);

		impl $name {
			pub const fn zero() -> Self {
				Self(0)
			}

			pub const fn as_u64(self) -> u64 {
				self.0
			}

			pub const fn as_usize(self) -> usize {
				self.0 as usize
			}

			/// Interpret the address as a pointer. The kernel is identity-mapped,
			/// so this is valid for physical addresses as well.
			pub const fn as_mut_ptr<T>(self) -> *mut T {
				self.0 as *mut T
			}
		}

		impl From<usize> for $name {
			fn from(addr: usize) -> Self {
				Self(addr as u64)
			}
		}

		impl Add<u64> for $name {
			type Output = Self;

			fn add(self, rhs: u64) -> Self {
				Self(self.0 + rhs)
			}
		}

		impl Add<usize> for $name {
			type Output = Self;

			fn add(self, rhs: usize) -> Self {
				Self(self.0 + rhs as u64)
			}
		}

		impl AddAssign for $name {
			fn add_assign(&mut self, rhs: Self) {
				self.0 += rhs.0;
			}
		}

		impl AddAssign<u64> for $name {
			fn add_assign(&mut self, rhs: u64) {
				self.0 += rhs;
			}
		}

		impl Sub for $name {
			type Output = Self;

			fn sub(self, rhs: Self) -> Self {
				Self(self.0 - rhs.0)
			}
		}

		impl Sub<u64> for $name {
			type Output = Self;

			fn sub(self, rhs: u64) -> Self {
				Self(self.0 - rhs)
			}
		}

		impl BitAnd<u64> for $name {
			type Output = u64;

			fn bitand(self, rhs: u64) -> u64 {
				self.0 & rhs
			}
		}

		impl fmt::LowerHex for $name {
			fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
				fmt::LowerHex::fmt(&self.0, f)
			}
		}

		impl fmt::UpperHex for $name {
			fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
				fmt::UpperHex::fmt(&self.0, f)
			}
		}
	};
}

address_type! {
	/// A physical address
	PhysAddr
}

address_type! {
	/// A virtual address
	VirtAddr
}
