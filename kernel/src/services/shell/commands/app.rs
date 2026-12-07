use alloc::{format, string::String, vec::Vec};

use crate::{
    kernel_core::process::{self, apps},
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
};

/// `app list` / `app run <name>`: start user programs by name.
pub struct AppCommand;

impl CommandHandler for AppCommand {
    fn name(&self) -> &'static str {
        "app"
    }

    fn description(&self) -> &'static str {
        "List and run user programs: app list, app run <name>"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            ["list"] | ["ls"] => list(console),
            ["run", name] => run(name, console),
            _ => {
                console.write_line("Usage:");
                console.write_line("  app list         - show available programs");
                console.write_line("  app run <name>   - start a program in user mode");
                console.write_line(
                    "  app run <path>   - start an ELF file from the CD, e.g. /apps/fib.elf",
                );
            }
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        let mut phrases: Vec<String> = Vec::new();
        phrases.push(String::from("app list"));
        for app in apps::list() {
            phrases.push(format!("app run {}", app.name));
        }
        let refs: Vec<&str> = phrases.iter().map(|s| s.as_str()).collect();
        complete_phrases(line, &refs)
    }
}

/// Shortcut for `app run welcome`.
pub struct WelcomeAppCommand;

impl CommandHandler for WelcomeAppCommand {
    fn name(&self) -> &'static str {
        "welcome"
    }

    fn description(&self) -> &'static str {
        "Run the welcome app (same as: app run welcome)"
    }

    fn execute(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        run("welcome", console);
        Ok(())
    }
}

fn list(console: &ConsoleClient) {
    console.write_line("NAME             SOURCE      SIZE");
    for app in apps::list() {
        console.write_line(&format!(
            "{:<16} {:<11} {} bytes",
            app.name,
            app.source.label(),
            app.size
        ));
    }
}

fn run(name: &str, console: &ConsoleClient) {
    let image = match apps::load(name) {
        Ok(image) => image,
        Err(apps::AppError::NotFound) => {
            console.write_line(&format!("No program named '{}'. Try: app list", name));
            return;
        }
        Err(apps::AppError::Cdrom(err)) => {
            console.write_line(&format!(
                "[APP] cannot read {} from the CD: {:?}",
                name, err
            ));
            return;
        }
    };
    match process::spawn_user_process_from_elf(&image) {
        Ok((handle, task_id)) => console.write_line(&format!(
            "[APP] {} started as PID {} (task {})",
            name,
            handle.id().raw(),
            task_id.0
        )),
        Err(err) => console.write_line(&format!("[APP] failed to start {}: {:?}", name, err)),
    }
}
