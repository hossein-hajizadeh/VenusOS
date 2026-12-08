//! cat: print files, or what comes in on stdin, to stdout.
//!
//!   cat notes.txt more.txt     the files, one after the other
//!   echo hi | cat              stdin (also when a file is `-`)
//!   cat > notes.txt            type a file; Ctrl+D on an empty line ends it

use std::env;
use std::fs::File;
use std::io::{self, Read, Write};
use std::process;

fn copy(mut from: impl Read, out: &mut impl Write) -> io::Result<()> {
    io::copy(&mut from, out)?;
    out.flush()
}

fn main() {
    let paths: Vec<String> = env::args().skip(1).collect();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if paths.is_empty() {
        if let Err(err) = copy(io::stdin().lock(), &mut out) {
            eprintln!("cat: {}", err);
            process::exit(1);
        }
        return;
    }
    let mut failed = false;
    for path in &paths {
        let result = if path == "-" {
            copy(io::stdin().lock(), &mut out)
        } else {
            File::open(path).and_then(|file| copy(file, &mut out))
        };
        if let Err(err) = result {
            eprintln!("cat: {}: {}", path, err);
            failed = true;
        }
    }
    if failed {
        process::exit(1);
    }
}
