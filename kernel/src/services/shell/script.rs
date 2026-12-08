//! Scripts: text files of shell commands, one per line, run one after the other (`.bat` files
//! in DOS, shell scripts on Linux).
//!
//! - an empty line, or one starting with `#`, is skipped;
//! - `$1` ... `$9` are the script's arguments, `$0` its name and `$*` all the arguments;
//! - every other line is a command, exactly as if it were typed (variables, wildcards, programs).
//!
//! A script runs by its name or path like a program: a file found in the search path (also as
//! `<name>.sh`) that is not an ELF program is a script. When the shell starts it runs
//! `/etc/profile` from the disk, or else from the CD, the way DOS ran AUTOEXEC.BAT.

use alloc::{format, string::String};
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::{fs, services::console::ConsoleClient};

/// Where the shell looks for the script it runs when it starts, in this order.
pub const PROFILES: [&str; 2] = ["/etc/profile", "/media/cdrom/etc/profile"];

/// How deep scripts may call scripts, so one that calls itself stops.
const MAX_DEPTH: usize = 8;

static DEPTH: AtomicUsize = AtomicUsize::new(0);

/// Run the first profile script that exists.
pub fn run_profile(console: &ConsoleClient) {
    for path in PROFILES {
        if let Ok(data) = fs::read_file(path) {
            run(&data, path, &[], console);
            return;
        }
    }
}

/// Run the script `text` (the bytes of the file `name`) with `args`.
pub fn run(text: &[u8], name: &str, args: &[&str], console: &ConsoleClient) {
    let Ok(text) = core::str::from_utf8(text) else {
        console.write_line(&format!("{}: not a program or a text script", name));
        return;
    };
    if DEPTH.fetch_add(1, Ordering::SeqCst) >= MAX_DEPTH {
        console.write_line(&format!("{}: scripts nested too deep", name));
    } else {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            super::handle_command(&arguments(line, name, args), console);
        }
    }
    DEPTH.fetch_sub(1, Ordering::SeqCst);
}

/// Put the script's arguments in for `$0` ... `$9` and `$*`.
fn arguments(line: &str, name: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            // `\$` stays for the variables to turn into a plain `$`.
            ('\\', Some('$')) => {
                chars.next();
                out.push_str("\\$");
            }
            ('$', Some(digit @ '0'..='9')) => {
                chars.next();
                let n = digit as usize - '0' as usize;
                let value = if n == 0 {
                    name
                } else {
                    args.get(n - 1).copied().unwrap_or("")
                };
                out.push_str(value);
            }
            ('$', Some('*')) => {
                chars.next();
                out.push_str(&args.join(" "));
            }
            _ => out.push(c),
        }
    }
    out
}
