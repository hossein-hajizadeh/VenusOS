use alloc::format;

use crate::{
    kernel_core::process::{self, bundled_apps},
    services::{
        console::ConsoleClient,
        shell::registry::{CommandHandler, CommandResult},
    },
};

/// Launches bundled user applications such as the welcome app.
pub struct WelcomeAppCommand;

impl CommandHandler for WelcomeAppCommand {
    fn name(&self) -> &'static str {
        "welcome"
    }

    fn description(&self) -> &'static str {
        "Launch the bundled VenusOS welcome app"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if !args.is_empty() {
            console.write_line("Usage: welcome");
            return Ok(());
        }

        console.write_line("[WELCOME] Starting welcome app...");
        match process::spawn_user_process_from_elf(bundled_apps::WELCOME_APP_ELF) {
            Ok((handle, task_id)) => {
                console.write_line(&format!(
                    "[WELCOME] PID {} launched as task {}",
                    handle.id().raw(),
                    task_id.0
                ));
            }
            Err(err) => {
                console.write_line(&format!(
                    "[WELCOME] Failed to launch welcome app: {:?}",
                    err
                ));
            }
        }
        Ok(())
    }
}
