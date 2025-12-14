use crate::{fs, services::console::ConsoleClient, trace_warn};
use alloc::{format, vec::Vec};
use core::str;

pub fn handle_fs_command(command: &str, console: &ConsoleClient) -> bool {
    if !command.starts_with("fs") {
        return false;
    }

    let rest = command.strip_prefix("fs").unwrap_or("").trim();
    if rest.is_empty() {
        console.write_line("fs commands: ls, cat <name>, w <name> <text>, delete <name>, format");
        return true;
    }

    if rest == "ls" {
        if let Err(err) = fs::simple::list_files(|name, size| {
            let line = format!("{} ({} bytes)", name, size);
            console.write_line(&line);
        }) {
            print_fs_error(console, err);
        }
        return true;
    }

    if let Some(name) = rest.strip_prefix("cat") {
        let name = name.trim();
        if name.is_empty() {
            console.write_line("fs cat <name>");
            return true;
        }
        let mut data = Vec::new();
        match fs::simple::read_file(name, &mut data) {
            Ok(()) => {
                if let Ok(text) = core::str::from_utf8(&data) {
                    console.write_line(text);
                } else {
                    console.write_line("<binary data>");
                }
            }
            Err(err) => print_fs_error(console, err),
        }
        return true;
    }

    if let Some(args) = rest
        .strip_prefix("write")
        .or_else(|| rest.strip_prefix("w"))
    {
        let args = args.trim();
        let mut parts = args.splitn(2, |c: char| c.is_whitespace());
        let name = parts.next().unwrap_or("").trim();
        let body = parts.next().unwrap_or("").trim_start();
        if name.is_empty() {
            console.write_line("fs w <name> <text>");
            return true;
        }
        match fs::simple::write_file(name, body.as_bytes()) {
            Ok(()) => console.write_line("fs write ok"),
            Err(err) => print_fs_error(console, err),
        }
        return true;
    }

    if let Some(name) = rest.strip_prefix("delete") {
        let name = name.trim();
        if name.is_empty() {
            console.write_line("fs delete <name>");
            return true;
        }
        match fs::simple::delete_file(name) {
            Ok(()) => console.write_line("fs delete ok"),
            Err(err) => print_fs_error(console, err),
        }
        return true;
    }

    if rest == "format" {
        match fs::simple::format() {
            Ok(()) => console.write_line("fs formatted"),
            Err(err) => print_fs_error(console, err),
        }
        return true;
    }

    console.write_line("Unknown fs command");
    true
}

fn print_fs_error(console: &ConsoleClient, err: fs::simple::FsError) {
    use fs::simple::FsError::*;
    let msg = match err {
        Disk(_) => "disk io error",
        NameTooLong => "file name too long",
        NotFound => "file not found",
        DirectoryFull => "directory full",
        NotInitialized => "filesystem not ready",
    };
    trace_warn!("[FS] error: {:?}", err);
    console.write_line(msg);
}
