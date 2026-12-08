//! head: the first lines of the input or of a file (10 unless `-n` says).
//!
//! ```text
//! fs ls /apps | head -n 3
//! head -n 5 notes.txt
//! ```
use std::io::{self, BufRead, BufReader, Write};
use std::{env, fs, process};

fn main() {
    let mut count = 10;
    let mut file = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-n" {
            count = match args.next().and_then(|n| n.parse().ok()) {
                Some(n) => n,
                None => {
                    eprintln!("usage: head [-n lines] [file]");
                    process::exit(2);
                }
            };
        } else {
            file = Some(arg);
        }
    }

    let input: Box<dyn BufRead> = match &file {
        Some(path) => match fs::File::open(path) {
            Ok(file) => Box::new(BufReader::new(file)),
            Err(err) => {
                eprintln!("head: {}: {}", path, err);
                process::exit(1);
            }
        },
        None => Box::new(io::stdin().lock()),
    };
    let mut out = io::stdout().lock();
    // Stopping early is the point: the program before `|` then stops too.
    for line in input.lines().map_while(Result::ok).take(count) {
        let _ = writeln!(out, "{}", line);
    }
}
