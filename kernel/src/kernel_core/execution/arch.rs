//! Architecture-specific user mode operations
//!
//! Currently supports x86_64.

#[cfg(target_arch = "x86_64")]
pub mod x86_64;

#[cfg(target_arch = "x86_64")]
pub use x86_64 as x86_64_arch;

#[cfg(not(target_arch = "x86_64"))]
compile_error!("User mode support only available for x86_64");
