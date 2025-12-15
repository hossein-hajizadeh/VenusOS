use crate::{arch, kernel_core::scheduler, services::console::ConsoleClient, trace_info};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::str;

mod command;
mod commands;
mod status_bar;

pub use command::CommandRegistry;
pub use status_bar::status_thread;

use commands::init_commands;

/// Execute a shell command from a string
/// This function mimics the behavior of a user typing a command and pressing Enter
pub fn execute_command(command: &str) {
    let console = match ConsoleClient::connect() {
        Ok(client) => client,
        Err(_) => return, // If console is not available, just return
    };

    let command = command.trim();
    if command.is_empty() {
        return;
    }

    // Initialize command registry
    let mut registry = CommandRegistry::new();
    init_commands(&mut registry);

    // Handle special commands that need immediate processing
    if handle_special_commands(command, &console) {
        // Command was handled specially
    } else {
        // Use command registry for all other commands
        let _ = registry.execute(command, &console);
    }

    trace_info!("[SHELL] Executed command: {}", command);
    scheduler::maybe_yield();
}

/// Process serial input and execute commands when Enter is pressed
/// This function should be called from the serial interrupt handler or main loop
pub fn process_serial_input() {
    use crate::drivers::serial;

    let mut command_buffer = String::new();

    // Check if there's serial input available
    while let Some(byte) = serial::try_read_byte() {
        match byte {
            b'\n' | b'\r' => {
                // Execute the command when Enter is pressed
                if !command_buffer.trim().is_empty() {
                    execute_command(&command_buffer);
                }
                command_buffer.clear();
            }
            b'\x08' | 0x7F => {
                // Backspace
                command_buffer.pop();
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                command_buffer.push(byte as char);
            }
            _ => {}
        }
    }
}

/// Initialize and start the VenusOS shell
pub fn start() {
    let console = ConsoleClient::connect().expect("console service not initialized");

    // Initialize command registry
    let mut registry = CommandRegistry::new();
    init_commands(&mut registry);

    console.write_line("VenusOS Shell v0.1.0");
    console.write_line("Type 'system help' for available commands.");
    console.write_line("");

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

        // Handle empty command
        if command.is_empty() {
            continue;
        }

        // Handle system commands that need special processing
        if handle_special_commands(command, &console) {
            // Command was handled specially
        } else {
            // Use command registry for all other commands
            registry.execute(command, &console);
        }

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}

/// Handle special system commands that need immediate processing
fn handle_special_commands(command: &str, console: &ConsoleClient) -> bool {
    // Handle legacy commands for backward compatibility
    // These map to the new command structure

    // Legacy memory commands
    if command.starts_with("mem_test ") {
        console.write_line("[DEPRECATED] Use 'debug mem test' instead of 'mem_test'");
        console.write_line("Example: debug mem test 0x1000 0x100");
        return true;
    }

    if command.starts_with("page_table ") {
        console.write_line("[DEPRECATED] Use 'debug page-table' instead of 'page_table'");
        console.write_line("Example: debug page-table 0x1000");
        return true;
    }

    if command.starts_with("memory_map ") {
        console.write_line("[DEPRECATED] Use 'debug memory-map' instead of 'memory_map'");
        console.write_line("Example: debug memory-map 1");
        return true;
    }

    // Legacy trace commands
    if command.starts_with("trace ") {
        console.write_line("[DEPRECATED] Use 'debug trace' instead of 'trace'");
        console.write_line("Example: debug trace stats");
        return true;
    }

    // Handle legacy single-word commands
    match command {
        "help" | "about" | "hello" | "test_user_space" | "tus" | "test_exit" | "clear"
        | "shutdown" | "poweroff" | "q" => {
            console.write_line(
                "[DEPRECATED] Commands are now organized. Use 'system help' to see new structure.",
            );
            console.write_line("Examples:");
            console.write_line("  'help' -> 'system help'");
            console.write_line("  'about' -> 'system about'");
            console.write_line("  'hello' -> 'test hello'");
            console.write_line("  'test_user_space' -> 'test user-space'");
            console.write_line("  'test_exit' -> 'test exit'");
            console.write_line("  'clear' -> 'system clear'");
            console.write_line("  'shutdown' -> 'system shutdown'");
            return true;
        }
        _ => false,
    }
}
