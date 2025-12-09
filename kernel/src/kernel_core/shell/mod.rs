use crate::{arch, kernel_core::console, trace_info};

pub fn start() {
    console::writeline("Shell ready. Type `help`.");
    loop {
        console::write("venus> ");
        let mut buffer = [0u8; 80];
        let len = console::read_line("", &mut buffer);
        if len == 0 {
            continue;
        }
        let input = core::str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        match command {
            "" => {}
            "help" => console::writeline("Commands: help, about, clear, shutdown"),
            "about" => console::writeline("VenusOS prototype shell."),
            "clear" => console::clear(),
            "shutdown" | "poweroff" => {
                console::writeline("Shutting down...");
                trace_info!("[SHELL] shutdown requested");
                arch::shutdown();
            }
            _ => console::writeline("Unknown command."),
        }

        trace_info!("[SHELL] command: {}", command);
    }
}
