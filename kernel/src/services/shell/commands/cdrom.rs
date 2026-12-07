use alloc::{format, string::String};

use crate::{
    fs::iso9660,
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
};

/// Read-only access to the CD in the ATAPI drive.
pub struct CdromCommand;

impl CommandHandler for CdromCommand {
    fn name(&self) -> &'static str {
        "cdrom"
    }

    fn description(&self) -> &'static str {
        "Browse the CD: cdrom ls [path], cdrom cat <path>"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            ["ls"] => ls("/", console),
            ["ls", path] => ls(path, console),
            ["cat", path] => cat(path, console),
            _ => {
                console.write_line("Usage:");
                console.write_line("  cdrom ls [path]   - list a folder on the CD (default /)");
                console.write_line("  cdrom cat <path>  - print a text file from the CD");
            }
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        complete_phrases(line, &["cdrom ls /apps", "cdrom ls /boot", "cdrom cat"])
    }
}

fn ls(path: &str, console: &ConsoleClient) {
    match iso9660::list_dir(path) {
        Ok(entries) => {
            for entry in entries {
                if entry.is_dir {
                    console.write_line(&format!("{}/", entry.name));
                } else {
                    console.write_line(&format!("{:<24} {} bytes", entry.name, entry.size));
                }
            }
        }
        Err(err) => console.write_line(&format!("cdrom: {}: {:?}", path, err)),
    }
}

fn cat(path: &str, console: &ConsoleClient) {
    match iso9660::read_file(path) {
        Ok(data) => match core::str::from_utf8(&data) {
            Ok(text) => console.write_line(text),
            Err(_) => console.write_line(&format!("<binary file, {} bytes>", data.len())),
        },
        Err(err) => console.write_line(&format!("cdrom: {}: {:?}", path, err)),
    }
}
