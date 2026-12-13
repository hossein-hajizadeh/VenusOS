#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app; primes uses only some of them.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

/// Prints the prime numbers below 100. It ships on a separate CD (`make apps-iso`), so it shows
/// that programs can come from any CD drive, not only the one VenusOS booted from.
#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::write_line("primes: the prime numbers below 100");
    for n in 2u64..100 {
        if (2..n).take_while(|d| d * d <= n).all(|d| n % d != 0) {
            let mut buf = [0u8; 20];
            let _ = console::write(format_u64(n, &mut buf));
            let _ = console::write(" ");
        }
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
