//! A Rust program with the standard library: println!, Vec, String, HashMap, files and the
//! environment, all through the Linux system calls that VenusOS answers.
use std::collections::HashMap;
use std::{env, fs};

fn main() {
    println!("Hello from Rust with std on VenusOS!");

    let args: Vec<String> = env::args().collect();
    println!("arguments: {:?}", &args[1..]);
    println!("PATH = {}", env::var("PATH").unwrap_or_default());

    let squares: Vec<u64> = (1..=10).map(|n| n * n).collect();
    println!(
        "squares: {:?}, sum {}",
        squares,
        squares.iter().sum::<u64>()
    );

    let mut words = HashMap::new();
    for word in "the quick fox and the lazy dog and the cat".split(' ') {
        *words.entry(word).or_insert(0) += 1;
    }
    let mut counted: Vec<_> = words.into_iter().collect();
    counted.sort();
    println!("word counts: {:?}", counted);

    let path = "/tmp/rs_hello.txt";
    let text = "written by Rust's std::fs\n".repeat(3);
    match fs::write(path, &text).and_then(|_| fs::read_to_string(path)) {
        Ok(back) if back == text => {
            println!("{}: wrote and read back {} bytes, ok", path, back.len())
        }
        Ok(_) => println!("{}: read back something else", path),
        Err(err) => println!("{}: {}", path, err),
    }
    match fs::read_dir("/media/cdrom") {
        Ok(entries) => {
            let names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            println!("/media/cdrom has {:?}", names);
        }
        Err(err) => println!("/media/cdrom: {}", err),
    }
    std::process::exit(7);
}
