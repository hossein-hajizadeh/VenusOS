use crate::{
    arch,
    kernel_core::scheduler,
    services::console::ConsoleClient,
    services::shell::registry::{CommandHandler, CommandResult},
    trace_info,
};
use alloc::format;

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
}

impl SystemCommand {
    fn handle_help_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line("VenusOS Shell Help");
        console.write_line("==================");
        console.write_line("");
        console.write_line("Available command categories:");
        console.write_line("");
        console.write_line("1. System Commands:");
        console.write_line("   system help       - Show this help");
        console.write_line("   system about      - Show system information");
        console.write_line("   system clear      - Clear console screen");
        console.write_line("   system shutdown   - Shutdown the system");
        console.write_line("");
        console.write_line("2. Debug Commands:");
        console.write_line("   debug mem test <start> <size>     - Test memory range");
        console.write_line("   debug page-table <addr>           - Show page table entry");
        console.write_line("   debug memory-map <pid>            - Show memory map");
        console.write_line("   debug dump-memory <addr> <len>    - Dump memory contents");
        console.write_line("   debug trace stats                 - Show trace statistics");
        console.write_line("   debug trace level <level>         - Set trace level");
        console.write_line("   debug trace filter <pattern>      - Set trace filter");
        console.write_line("   debug trace clear                 - Clear trace filters");
        console.write_line("   debug trace recent [count]        - Show recent traces");
        console.write_line("");
        console.write_line("3. File System Commands:");
        console.write_line("   fs ls                              - List files");
        console.write_line("   fs cat <name>                      - Display file content");
        console.write_line("   fs write <name> <text>             - Write file");
        console.write_line("   fs delete <name>                   - Delete file");
        console.write_line("   fs format                          - Format file system");
        console.write_line("");
        console.write_line("4. Test Commands:");
        console.write_line("   test hello                         - Create hello world process");
        console.write_line("   test user-space                    - Test user space functionality");
        console
            .write_line("   test exit                          - Test process exit functionality");
        console.write_line("");
        console.write_line("Note: Commands are now organized hierarchically.");
        console.write_line("Use 'help <category>' for detailed help on specific category.");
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
