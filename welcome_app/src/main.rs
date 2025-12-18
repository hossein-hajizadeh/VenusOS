#![no_std]
#![no_main]

mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::clear();
    let _ = console::write_line("=== Welcome to VenusOS ===");
    let _ = console::write("[welcome_app] ");
    let _ = console::write_line("This app speaks through your syscall layer.");
    process::exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    let _ = console::write_line("[welcome_app] panic encountered");
    process::exit(1);
}
