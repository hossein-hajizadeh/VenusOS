//! wc: count the lines, words and bytes of the input or of files.
//!
//! ```text
//! fs ls /apps | wc        lines, words, bytes of the input
//! wc -l notes.txt         only the lines
//! ```
use std::io::{self, Read};
use std::{env, fs};

fn main() {
    let mut only_lines = false;
    let mut files = Vec::new();
    for arg in env::args().skip(1) {
        if arg == "-l" {
            only_lines = true;
        } else {
            files.push(arg);
        }
    }
    let show = |counts: (usize, usize, usize), label: &str| {
        let (lines, words, bytes) = counts;
        if only_lines {
            println!("{} {}", lines, label);
        } else {
            println!("{:>7} {:>7} {:>7} {}", lines, words, bytes, label);
        }
    };

    if files.is_empty() {
        let mut data = Vec::new();
        let _ = io::stdin().read_to_end(&mut data);
        show(count(&data), "");
        return;
    }
    let mut total = (0, 0, 0);
    for path in &files {
        match fs::read(path) {
            Ok(data) => {
                let counts = count(&data);
                total = (total.0 + counts.0, total.1 + counts.1, total.2 + counts.2);
                show(counts, path);
            }
            Err(err) => eprintln!("wc: {}: {}", path, err),
        }
    }
    if files.len() > 1 {
        show(total, "total");
    }
}

/// (lines, words, bytes): lines are the `\n`s, words the runs of non-space characters.
fn count(data: &[u8]) -> (usize, usize, usize) {
    let lines = data.iter().filter(|&&b| b == b'\n').count();
    let words = data
        .split(|b| b.is_ascii_whitespace())
        .filter(|word| !word.is_empty())
        .count();
    (lines, words, data.len())
}
