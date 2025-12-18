#![no_std]
#![no_main]
#![feature(abi_x86_interrupt, alloc_error_handler)]
#![allow(
    dead_code,
    unused_imports,
    unused_mut,
    unused_parens,
    function_casts_as_integer,
    static_mut_refs
)]

extern crate alloc;

// #[path = "../../apps/mod.rs"]
// mod apps;
mod arch;
mod boot;
mod bootinfo;
mod drivers;
mod fs;
mod kernel_core;
mod libs;
mod panic;
mod runtime_testing;
mod services;

use kernel_core::memory::bump::BumpAllocator;

#[global_allocator]
static GLOBAL_ALLOCATOR: BumpAllocator = BumpAllocator::new();

/// Main kernel entry point - delegates to boot module
#[no_mangle]
pub extern "C" fn kmain(multiboot_magic: u32, multiboot_info_addr: u64) -> ! {
    crate::boot::boot_kernel(multiboot_magic, multiboot_info_addr)
}

/// Exit the current process with the given exit code
///
/// This function never returns - it terminates the current process
/// and transfers control back to the scheduler.
#[no_mangle]
pub extern "C" fn process_exit(exit_code: i32) -> ! {
    crate::kernel_core::process::process_exit(exit_code)
}
