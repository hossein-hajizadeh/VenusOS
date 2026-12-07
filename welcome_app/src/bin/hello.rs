#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app; hello uses only some of them.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::write_line("Hello from a VenusOS user program!");
    let _ = console::write_line("I am not built into the kernel: GRUB loaded me as a");
    let _ = console::write_line("Multiboot2 module from /boot/apps/hello.elf.");
    process::exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    process::exit(1);
}
