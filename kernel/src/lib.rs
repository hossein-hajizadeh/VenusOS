#![no_std]
#![no_main]
#![feature(abi_x86_interrupt, alloc_error_handler)]
// Globals such as the GDT, IDT and console state are plain `static mut`s that are only
// touched during single-core init or with interrupts disabled.
#![allow(static_mut_refs)]

extern crate alloc;

mod arch;
mod boot;
mod bootinfo;
mod diagnostics;
mod drivers;
mod fs;
mod input;
mod ipc;
mod memory;
mod panic;
mod process;
mod runtime_testing;
mod scheduler;
mod services;
mod sync;
mod syscall;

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
    crate::process::process_exit(exit_code)
}
