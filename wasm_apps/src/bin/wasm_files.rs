//! A WebAssembly program that uses files through WASI: writes one, reads it back, checks its
//! size, appends, lists a folder and deletes the file. "wasm_files" on VenusOS.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process;

fn check(what: &str, ok: bool) {
    println!("  {:<44}{}", what, if ok { "ok" } else { "FAILED" });
    if !ok {
        process::exit(1);
    }
}

fn main() {
    let path = "/tmp/from_wasm.txt";
    let text = "a line written by a WebAssembly program\n".repeat(100);
    println!("files: {}", path);

    let written = fs::write(path, &text);
    check("write 4 KB", written.is_ok());
    let back = fs::read_to_string(path).unwrap_or_default();
    check("read it back, the same text", back == text);
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    check("the size is right", size == text.len() as u64);

    let appended = OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(b"one more line\n"));
    check("append a line", appended.is_ok());
    let back = fs::read_to_string(path).unwrap_or_default();
    check("it is at the end", back.ends_with("one more line\n"));

    let names: Vec<String> = fs::read_dir("/tmp")
        .map(|dir| {
            dir.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    check(
        "the folder lists it",
        names.iter().any(|n| n == "from_wasm.txt"),
    );

    check("delete it", fs::remove_file(path).is_ok());
    check("it is gone", fs::metadata(path).is_err());
    println!("all checks passed");
}
