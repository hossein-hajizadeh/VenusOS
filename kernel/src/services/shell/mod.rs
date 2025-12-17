use crate::services::console;
use crate::{arch, kernel_core::scheduler, services::console::ConsoleClient, trace_info};
use alloc::{string::String, vec::Vec};
use core::cmp;
use core::str;
use spin::{Mutex, Once};

mod commands;
mod registry;

use commands::init_commands;
pub use registry::CommandRegistry;

static SHELL_REGISTRY: Once<Mutex<CommandRegistry>> = Once::new();

fn registry() -> &'static Mutex<CommandRegistry> {
    SHELL_REGISTRY.call_once(|| {
        let mut registry = CommandRegistry::new();
        init_commands(&mut registry);
        Mutex::new(registry)
    })
}

/// Ensure a shared registry exists before commands start running.
pub fn init_runtime() {
    let _ = registry().lock();
}

/// Execute a command from a string using a temporary console client.
pub fn execute_command(command: &str) {
    let command = command.trim();
    if command.is_empty() {
        return;
    }

    let console = match ConsoleClient::connect() {
        Ok(client) => client,
        Err(_) => return,
    };

    registry().lock().execute(command, &console);
    trace_info!("[SHELL] Executed command: {}", command);
    scheduler::maybe_yield();
}

/// Process any serial input waiting in the buffer.
pub fn process_serial_input() {
    use crate::drivers::serial;

    let mut command_buffer = String::new();

    while let Some(byte) = serial::try_read_byte() {
        match byte {
            b'\n' | b'\r' => {
                if !command_buffer.trim().is_empty() {
                    execute_command(&command_buffer);
                }
                command_buffer.clear();
            }
            b'\x08' | 0x7F => {
                command_buffer.pop();
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                command_buffer.push(byte as char);
            }
            _ => {}
        }
    }
}

/// Handle a command while reusing the existing console client.
pub fn handle_command(command: &str, console: &ConsoleClient) {
    registry().lock().execute(command, console);
}

/// Start the interactive shell loop.
pub fn start() {
    init_runtime();
    console::register_completion(complete_command_line);
    let console = ConsoleClient::connect().expect("console service not initialized");

    console.write_line("VenusOS Shell v0.1.0");
    console.write_line("Type 'system help' for available commands.");
    console.write_line("");

    let mut buffer = [0u8; 80];

    loop {
        console.write("venus> ");
        let len = console.read_line("", &mut buffer);

        if len == 0 {
            continue;
        }

        let input = str::from_utf8(&buffer[..len]).unwrap_or("");
        let command = input.trim();

        if len == 1 && buffer[0] == 0x03 {
            console.write_line("^C");
            console.write_line("Shutting down...");
            trace_info!("[SHELL] Ctrl+C shutdown requested");
            arch::shutdown();
        }

        if command.is_empty() {
            continue;
        }

        handle_command(command, &console);
        console::push_history(command);

        trace_info!("[SHELL] command: {}", command);
        scheduler::maybe_yield();
    }
}

fn complete_command_line(line: &str) -> Option<String> {
    let leading_ws = line.bytes().take_while(|b| b.is_ascii_whitespace()).count();
    let remainder = &line[leading_ws..];

    if remainder.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }

    let mut registry_guard = registry().lock();
    let mut matches: Vec<&'static str> = registry_guard
        .iter()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with(remainder))
        .collect();
    drop(registry_guard);

    if matches.is_empty() {
        return None;
    }

    matches.sort_unstable();

    if matches.len() == 1 {
        let mut result = String::from(&line[..leading_ws]);
        result.push_str(matches[0]);
        result.push(' ');
        return Some(result);
    }

    if remainder.is_empty() {
        return None;
    }

    let common_len = longest_common_prefix_len(&matches);
    if common_len > remainder.len() {
        let mut result = String::from(&line[..leading_ws]);
        result.push_str(&matches[0][..common_len]);
        return Some(result);
    }

    None
}

fn longest_common_prefix_len(entries: &[&str]) -> usize {
    if entries.is_empty() {
        return 0;
    }

    let first = entries[0].as_bytes();
    let mut prefix_len = first.len();

    for name in entries.iter().skip(1) {
        let bytes = name.as_bytes();
        let limit = cmp::min(prefix_len, bytes.len());
        let mut i = 0;
        while i < limit && first[i] == bytes[i] {
            i += 1;
        }
        prefix_len = i;
        if prefix_len == 0 {
            break;
        }
    }

    prefix_len
}
