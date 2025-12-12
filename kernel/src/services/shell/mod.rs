use core::str;

use alloc::{format, vec::Vec};

use crate::{
    apps, arch, fs, kernel_core::scheduler, services::console::ConsoleClient, trace_info,
    trace_warn,
};

pub fn start() {
    let console = ConsoleClient::connect().expect("console service not initialized");
    console.write_line("Shell ready. Type `help`.");
    loop {
        console.write("venus> ");
        let mut buffer = [0u8; 80];
        let len = console.read_line("", &mut buffer);
        if len == 0 {
            continue;
        }
        let input = core::str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        if handle_fs_command(command, &console) {
            // already handled
        } else {
            match command {
                "" => {}
                "help" => console.write_line(
                    "Commands: help, about, mem_watch, sys_demo, clear, shutdown, fs ...",
                ),
                "about" => console.write_line("VenusOS prototype shell."),
                "mem_watch" | "memwatch" => apps::mem_watch::run(),
                "sys_demo" | "syscall_demo" => apps::syscall_demo::run(),
                "clear" => console.clear(),
                "shutdown" | "poweroff" => {
                    console.write_line("Shutting down...");
                    trace_info!("[SHELL] shutdown requested");
                    arch::shutdown();
                }
                _ => console.writeline("Unknown command."),
            }
        }

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}

fn handle_fs_command(command: &str, console: &ConsoleClient) -> bool {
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

pub fn status_thread() {
    const ROW: usize = 0;
    const LABEL: &str = "status ticks: ";
    const STATUS_WIDTH: usize = 40;
    const STATUS_COL_START: usize = 80 - STATUS_WIDTH;
    const STATUS_CLEAR: &str = "                                        ";

    let console = ConsoleClient::connect().expect("console service not initialized");
    let mut counter: u64 = 0;
    loop {
        console.write_str_at(ROW, STATUS_COL_START, STATUS_CLEAR);
        let mut buffer = [0u8; 20];
        let digits = to_decimal(counter, &mut buffer);
        let total = LABEL.len() + digits;
        let offset = STATUS_WIDTH.saturating_sub(total);
        let col = STATUS_COL_START + offset;
        if let Ok(text) = str::from_utf8(&buffer[..digits]) {
            console.write_str_at(ROW, col, LABEL);
            console.write_str_at(ROW, col + LABEL.len(), text);
        }
        counter = counter.wrapping_add(1);
        scheduler::yield_now();
    }
}

fn to_decimal(mut value: u64, out: &mut [u8; 20]) -> usize {
    if value == 0 {
        out[0] = b'0';
        return 1;
    }

    let mut len = 0;
    while value > 0 {
        out[len] = b'0' + (value % 10) as u8;
        value /= 10;
        len += 1;
    }

    for i in 0..len / 2 {
        out.swap(i, len - 1 - i);
    }

    len
}
