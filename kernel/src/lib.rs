#![no_std]
#![no_main]

mod hal;
mod shell;
mod task;

use core::panic::PanicInfo;

#[no_mangle]
pub extern "C" fn kmain(_multiboot_magic: u32, _multiboot_info_addr: u64) -> ! {
    shell::start();
    halt()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    halt()
}

fn halt() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}
