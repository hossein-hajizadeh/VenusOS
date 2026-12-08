#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app; fib uses only some of them.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

/// Prints the first Fibonacci numbers. This program is not in the kernel and not a GRUB
/// module: it is a plain file on the CD (/media/cdrom/apps/fib.elf) that the kernel reads when started.
#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::write_line("fib: the first 20 Fibonacci numbers");
    let (mut a, mut b) = (0u64, 1u64);
    for _ in 0..20 {
        let mut buf = [0u8; 20];
        let _ = console::write(format_u64(a, &mut buf));
        let _ = console::write(" ");
        (a, b) = (b, a + b);
    }
    let _ = console::write("\n");
    process::exit(0);
}

/// There is no allocator or `format!` in user space yet, so print numbers by hand.
fn format_u64(mut value: u64, buf: &mut [u8; 20]) -> &str {
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    core::str::from_utf8(&buf[pos..]).unwrap_or("?")
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    process::exit(1);
}
