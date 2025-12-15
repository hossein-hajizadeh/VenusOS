use crate::{arch, kernel_core::scheduler, services::console::ConsoleClient, trace_info};
use alloc::vec::Vec;
use core::str;

mod debug_commands;
mod fs_commands;
mod status_bar;
mod test_commands;

pub use status_bar::status_thread;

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

        // Check for Ctrl+C (ETX character)
        if len == 1 && buffer[0] == 0x03 {
            console.write_line("^C");
            console.write_line("Shutting down...");
            trace_info!("[SHELL] Ctrl+C shutdown requested");
            arch::shutdown();
        }

        if fs_commands::handle_fs_command(command, &console) {
            // already handled
        } else {
            match command {
                "" => {}
                "help" => console.write_line(
                    "Commands: help, about, hello, test_user_space, clear, shutdown, mem_test, page_table, memory_map, fs ...",
                ),
                "about" => console.write_line("VenusOS prototype shell."),

                "hello" => test_commands::create_hello_process(&console),
                "test_user_space" | "tus"|  "est_user_space" => test_commands::test_user_space_functionality(&console),
                "clear" => console.clear(),
                "shutdown" | "poweroff"| "q" => {
                    console.write_line("Shutting down...");
                    trace_info!("[SHELL] shutdown requested");
                    arch::shutdown();
                }

                cmd if cmd.starts_with("mem_test ") || cmd.starts_with("page_table ") || cmd.starts_with("memory_map ") => {
                    let parts: Vec<&str> = command.split_whitespace().collect();
                    debug_commands::handle_memory_command(&console, &parts);
                }
                cmd if cmd.starts_with("trace ") => {
                    let parts: Vec<&str> = command.split_whitespace().collect();
                    debug_commands::handle_trace_command(&console, &parts);
                }
                _ => console.writeline("Unknown command."),
            }
        }

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}
