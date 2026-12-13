//! sort: the lines of the input or of files, in order.
//!
//! ```text
//! fs ls /apps | sort -r     in reverse order
//! sort -n numbers.txt       by number (10 after 9), not as text
//! sort -u names.txt         each line once
//! ```
use std::io::{self, BufRead, BufReader, Write};
use std::{env, fs};

fn main() {
    let (mut reverse, mut numeric, mut unique) = (false, false, false);
    let mut files = Vec::new();
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-r" => reverse = true,
            "-n" => numeric = true,
            "-u" => unique = true,
            _ => files.push(arg),
        }
    }

    let mut lines: Vec<String> = Vec::new();
    if files.is_empty() {
        lines.extend(io::stdin().lock().lines().map_while(Result::ok));
    }
    for path in &files {
        match fs::File::open(path) {
            Ok(file) => lines.extend(BufReader::new(file).lines().map_while(Result::ok)),
            Err(err) => eprintln!("sort: {}: {}", path, err),
        }
    }

    if numeric {
        // Lines that do not start with a number come first, as with GNU sort.
        let key = |line: &String| line.trim().parse::<f64>().unwrap_or(f64::NEG_INFINITY);
        lines.sort_by(|a, b| key(a).total_cmp(&key(b)));
    } else {
        lines.sort();
    }
    if reverse {
        lines.reverse();
    }
    if unique {
        lines.dedup();
    }
    let mut out = io::stdout().lock();
    for line in lines {
        let _ = writeln!(out, "{}", line);
    }
}
