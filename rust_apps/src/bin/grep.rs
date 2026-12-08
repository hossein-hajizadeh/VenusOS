//! grep: show the lines that contain a text.
//!
//! ```text
//! fs ls /apps | grep elf        lines of the input with "elf" in them
//! grep -i venus notes.txt       in a file, ignoring upper and lower case
//! grep -v -n x a.txt b.txt      lines WITHOUT x, with their numbers; -c only counts
//! ```
use std::io::{self, BufRead, BufReader, Write};
use std::{env, fs, process};

#[derive(Default)]
struct Options {
    ignore_case: bool,
    invert: bool,
    numbers: bool,
    count: bool,
}

fn main() {
    let mut options = Options::default();
    let mut rest = Vec::new();
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-i" => options.ignore_case = true,
            "-v" => options.invert = true,
            "-n" => options.numbers = true,
            "-c" => options.count = true,
            _ => rest.push(arg),
        }
    }
    let Some((pattern, files)) = rest.split_first() else {
        eprintln!("usage: grep [-i] [-v] [-n] [-c] <text> [files]");
        process::exit(2);
    };
    let pattern = if options.ignore_case {
        pattern.to_lowercase()
    } else {
        pattern.clone()
    };

    let mut found = false;
    if files.is_empty() {
        found = search(io::stdin().lock(), &pattern, &options, None);
    }
    for path in files {
        match fs::File::open(path) {
            Ok(file) => {
                let label = (files.len() > 1).then_some(path.as_str());
                found |= search(BufReader::new(file), &pattern, &options, label);
            }
            Err(err) => eprintln!("grep: {}: {}", path, err),
        }
    }
    // As on Linux: 0 if a line matched, 1 if none did.
    process::exit(if found { 0 } else { 1 });
}

/// Print the matching lines of `input`, each after `label:` if given. True if any matched.
fn search(input: impl BufRead, pattern: &str, options: &Options, label: Option<&str>) -> bool {
    let mut out = io::stdout().lock();
    let mut count = 0;
    for (number, line) in input.lines().map_while(Result::ok).enumerate() {
        let haystack = if options.ignore_case {
            line.to_lowercase()
        } else {
            line.clone()
        };
        if haystack.contains(pattern) == options.invert {
            continue;
        }
        count += 1;
        if options.count {
            continue;
        }
        if let Some(label) = label {
            let _ = write!(out, "{}:", label);
        }
        if options.numbers {
            let _ = write!(out, "{}:", number + 1);
        }
        let _ = writeln!(out, "{}", line);
    }
    if options.count {
        match label {
            Some(label) => {
                let _ = writeln!(out, "{}:{}", label, count);
            }
            None => {
                let _ = writeln!(out, "{}", count);
            }
        }
    }
    count > 0
}
