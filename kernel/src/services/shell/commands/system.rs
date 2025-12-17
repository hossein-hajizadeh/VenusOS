use crate::{
    arch,
    kernel_core::scheduler,
    services::console::ConsoleClient,
    services::shell::{
        commands::init_commands,
        completion::complete_phrases,
        registry::{CommandHandler, CommandRegistry, CommandResult},
    },
    trace_info,
};
use alloc::{format, string::String, vec::Vec};

/// System command handler for basic system operations
pub struct SystemCommand;

impl CommandHandler for SystemCommand {
    fn name(&self) -> &'static str {
        "system"
    }

    fn description(&self) -> &'static str {
        "System commands: help, about, clear, shutdown"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            console.write_line("System commands:");
            console.write_line("  system help        - Show this help");
            console.write_line("  system about       - Show system information");
            console.write_line("  system clear       - Clear console screen");
            console.write_line("  system shutdown    - Shutdown the system");
            return Ok(());
        }

        match args[0] {
            "help" => self.handle_help_command(args, console),
            "about" => self.handle_about_command(args, console),
            "clear" => self.handle_clear_command(args, console),
            "shutdown" | "poweroff" => self.handle_shutdown_command(args, console),
            _ => {
                console.write_line(&format!("Unknown system command: {}", args[0]));
                Ok(())
            }
        }
    }
    fn complete(&self, line: &str) -> Option<String> {
        const COMMAND_VARIANTS: &[&str] = &[
            "system ",
            "system help",
            "system shutdown",
            "system about",
            "system clear",
        ];

        complete_phrases(line, COMMAND_VARIANTS)
    }
}

impl SystemCommand {
    fn handle_help_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line("VenusOS Shell Help");
        console.write_line("==================");
        console.write_line("");
        console.write_line("Available commands:");
        console.write_line("");

        let mut registry = CommandRegistry::new();
        init_commands(&mut registry);

        for (name, handler) in registry.iter() {
            console.write_line(&format!("  {} - {}", name, handler.description()));
        }

        console.write_line("");
        console.write_line("Note: Commands are organized; use 'help <category>' for more detail.");
        Ok(())
    }

    fn handle_about_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line("VenusOS Prototype Operating System");
        console.write_line("==================================");
        console.write_line("Version: 0.1.0 (Refactored)");
        console.write_line("Architecture: x86_64");
        console.write_line("Shell: Modular Command System");
        console.write_line("");
        console.write_line("Features:");
        console.write_line("  - Modular command structure");
        console.write_line("  - Debug memory and trace commands");
        console.write_line("  - File system operations");
        console.write_line("  - User space testing");
        console.write_line("  - Process management");
        console.write_line("");
        console.write_line("Built with Rust for educational purposes.");
        Ok(())
    }

    fn handle_clear_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.clear();
        console.write_line("VenusOS Shell - Cleared");
        console.write_line("Type 'system help' for available commands.");
        console.write_line("");
        Ok(())
    }

    fn handle_shutdown_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line("Shutting down VenusOS...");
        console.write_line("Thank you for using VenusOS!");
        trace_info!("[SHELL] System shutdown requested");

        // Give a moment for the message to be displayed
        for _ in 0..1000 {
            scheduler::maybe_yield();
        }

        arch::shutdown();
        Ok(())
    }
}
