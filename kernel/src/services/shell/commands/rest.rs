use crate::{
    arch,
    kernel_core::scheduler,
    services::console::ConsoleClient,
    services::shell::registry::{CommandHandler, CommandResult},
    trace_info,
};
use alloc::{format, string::String};

/// Restart command handler
pub struct RestCommand;

impl CommandHandler for RestCommand {
    fn name(&self) -> &'static str {
        "rest"
    }

    fn description(&self) -> &'static str {
        "Restart the system"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if !args.is_empty() {
            console.write_line(&format!("Usage: rest"));
            return Ok(());
        }
        console.write_line("Restarting VenusOS...");
        trace_info!("[SHELL] System restart requested");

        for _ in 0..1000 {
            scheduler::maybe_yield();
        }

        arch::reboot();
    }

    fn complete(&self, line: &str) -> Option<String> {
        if "rest".starts_with(line) {
            Some(String::from("rest"))
        } else {
            None
        }
    }
}
