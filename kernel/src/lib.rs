#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

mod drivers;
mod hal;
mod memory;
mod shell;
mod task;

use core::{alloc::Layout, panic::PanicInfo};
use memory::bump::BumpAllocator;

#[global_allocator]
static GLOBAL_ALLOCATOR: BumpAllocator = BumpAllocator::new();

#[no_mangle]
pub extern "C" fn kmain(_multiboot_magic: u32, _multiboot_info_addr: u64) -> ! {
    drivers::serial::init();
    drivers::serial::write_str("VenusOS booting\n");
    shell::start();
    halt()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    drivers::serial::write_str("panic\n");
    halt()
}

#[alloc_error_handler]
fn alloc_error(_layout: Layout) -> ! {
    drivers::serial::write_str("allocation error\n");
    halt()
}

fn halt() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}
