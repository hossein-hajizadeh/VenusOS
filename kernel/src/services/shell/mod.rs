use core::str;

use crate::{apps, arch, kernel_core::scheduler, services::console::ConsoleClient, trace_info};

pub fn start() {
    let console = ConsoleClient::connect().expect("console service not initialized");
    console.writeline("Shell ready. Type `help`.");
    loop {
        console.write("venus> ");
        let mut buffer = [0u8; 80];
        let len = console.read_line("", &mut buffer);
        if len == 0 {
            continue;
        }
        let input = core::str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        match command {
            "" => {}
            "help" => {
                console.writeline("Commands: help, about, mem_watch, sys_demo, clear, shutdown")
            }
            "about" => console.writeline("VenusOS prototype shell."),
            "mem_watch" | "memwatch" => apps::mem_watch::run(),
            "sys_demo" | "syscall_demo" => apps::syscall_demo::run(),
            "clear" => console.clear(),
            "shutdown" | "poweroff" => {
                console.writeline("Shutting down...");
                trace_info!("[SHELL] shutdown requested");
                arch::shutdown();
            }
            _ => console.writeline("Unknown command."),
        }

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}

pub fn status_thread() {
    const ROW: usize = 24;
    const LABEL: &str = "status ticks: ";

    let console = ConsoleClient::connect().expect("console service not initialized");
    let mut counter: u64 = 0;
    loop {
        console.write_str_at(ROW, 0, LABEL);
        let mut buffer = [0u8; 20];
        let digits = to_decimal(counter, &mut buffer);
        if let Ok(text) = str::from_utf8(&buffer[..digits]) {
            console.write_str_at(ROW, LABEL.len(), text);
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
