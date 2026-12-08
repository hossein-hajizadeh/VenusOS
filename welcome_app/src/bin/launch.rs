#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

/// The programs launch starts, one after the other, with their arguments.
const PROGRAMS: [(&str, &str); 3] = [
    ("c_hello", "started by launch"),
    ("primes", ""),
    ("no_such_program", ""),
];

/// Starts other programs from Rust, waits for each and prints its exit code: the same as
/// posix_spawn and waitpid in C (c_menu), through VenusOS's own system calls 22 and 23.
#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    for (program, arguments) in PROGRAMS {
        let _ = console::write("[launch] starting ");
        let _ = console::write_line(program);
        match process::spawn(program, arguments) {
            Ok(pid) => {
                let mut buf = [0u8; 20];
                let code = process::wait(pid).map_or(-1, |code| code as i64);
                let _ = console::write("[launch] pid ");
                let _ = console::write(format_i64(pid as i64, &mut buf));
                let _ = console::write(" ended with code ");
                let _ = console::write_line(format_i64(code, &mut buf));
            }
            Err(process::Error(err)) => {
                let mut buf = [0u8; 20];
                let _ = console::write("[launch] cannot start it, error ");
                let _ = console::write_line(format_i64(err, &mut buf));
            }
        }
    }
    process::exit(0);
}

/// There is no allocator or `format!` in user space yet, so print numbers by hand.
fn format_i64(value: i64, buf: &mut [u8; 20]) -> &str {
    let mut pos = buf.len();
    let mut rest = value.unsigned_abs();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if value < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    core::str::from_utf8(&buf[pos..]).unwrap_or("?")
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    process::exit(1);
}
