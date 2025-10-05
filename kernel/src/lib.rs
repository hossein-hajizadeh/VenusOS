#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

mod console;
mod drivers;
mod memory;

use core::{alloc::Layout, panic::PanicInfo};
use memory::bump::BumpAllocator;

#[global_allocator]
static GLOBAL_ALLOCATOR: BumpAllocator = BumpAllocator::new();

#[no_mangle]
pub extern "C" fn kmain(_multiboot_magic: u32, _multiboot_info_addr: u64) -> ! {
    console::clear();
    console::blink();
    console::writeline("Booting VenusOS...");
    drivers::serial::init();
    drivers::keyboard::init();
    prompt_for_username();
    halt()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    halt()
}

#[alloc_error_handler]
fn alloc_error(_layout: Layout) -> ! {
    halt()
}

fn halt() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

fn prompt_for_username() {
    const PROMPT_ROW: usize = 2;
    const GREETING_ROW: usize = PROMPT_ROW + 1;
    const PROMPT_TEXT: &str = "Enter your name: ";

    console::clear_row(PROMPT_ROW);
    console::clear_row(GREETING_ROW);
    console::set_position(PROMPT_ROW, 0);

    let mut buffer = [0u8; 64];
    let len = console::read_line(PROMPT_TEXT, &mut buffer);
    let entered = core::str::from_utf8(&buffer[..len]).unwrap_or("friend");
    let entered = if entered.is_empty() {
        "friend"
    } else {
        entered
    };
    console::clear_row(GREETING_ROW);
    console::set_position(GREETING_ROW, 0);
    console::write("Welcome, ");
    console::write(entered);
    console::write("!\n");
}
