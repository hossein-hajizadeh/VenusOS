#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, fs, process};

/// A small program that uses the keyboard and the file system: it asks for a line of text,
/// saves it in /notes on the disk, lists the folder, reads the note back, and prints a file
/// from the CD.
#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::write_line("notes: type a line and press Enter");
    let mut line = [0u8; 120];
    let text = match console::read_line(&mut line) {
        Ok(text) => text,
        Err(_) => fail("could not read the keyboard"),
    };

    match fs::write("/notes/note.txt", text.as_bytes()) {
        Ok(_) => {}
        Err(fs::Error::NotFormatted) => fail("the disk is not formatted (fs format)"),
        Err(_) => fail("could not write /notes/note.txt"),
    }

    let _ = console::write_line("files in /notes:");
    let mut listing = [0u8; 512];
    if let Ok(names) = fs::list("/notes", &mut listing) {
        for name in names.lines() {
            let _ = console::write("  ");
            let _ = console::write_line(name);
        }
    }

    let mut saved = [0u8; 120];
    if let Ok(len) = fs::read("/notes/note.txt", &mut saved) {
        let _ = console::write("read back: ");
        let _ = console::write_line(core::str::from_utf8(&saved[..len]).unwrap_or("?"));
    }

    let mut readme = [0u8; 256];
    match fs::read("/media/cdrom/readme.txt", &mut readme) {
        Ok(len) => {
            let _ = console::write("from the CD: ");
            let _ = console::write(core::str::from_utf8(&readme[..len]).unwrap_or("?"));
        }
        Err(_) => {
            let _ = console::write_line("no CD readme");
        }
    }
    process::exit(0);
}

fn fail(message: &str) -> ! {
    let _ = console::write("notes: ");
    let _ = console::write_line(message);
    process::exit(1);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    process::exit(1);
}
