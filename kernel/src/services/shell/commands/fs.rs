use crate::{
    fs,
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandError, CommandHandler, CommandResult},
        },
    },
    trace_warn,
};
use alloc::string::String;
use alloc::{format, vec, vec::Vec};
use core::str;

/// File system command handler
pub struct FsCommand;

impl CommandHandler for FsCommand {
    fn name(&self) -> &'static str {
        "fs"
    }

    fn description(&self) -> &'static str {
        "File system commands: ls, cat, write, delete, format"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() {
            console.write_line("File system commands:");
            console.write_line("  fs ls                  - List files");
            console.write_line("  fs cat <name>          - Display file content");
            console.write_line("  fs write <name> <text> - Write file");
            console.write_line("  fs delete <name>       - Delete file");
            console.write_line("  fs format              - Format file system");
            return Ok(());
        }

        match args[0] {
            "ls" => self.handle_ls_command(args, console),
            "cat" => self.handle_cat_command(args, console),
            "write" | "w" => self.handle_write_command(args, console),
            "delete" => self.handle_delete_command(args, console),
            "format" => self.handle_format_command(args, console),
            _ => {
                console.write_line(&format!("Unknown fs command: {}", args[0]));
                Ok(())
            }
        }
    }

    fn complete(&self, line: &str) -> Option<String> {
        const COMMAND_VARIANTS: &[&str] = &[
            "fs format",
            "fs delete",
            "fs write /disk/a this is a test",
            "fs ls",
            "fs cat /disk/a",
        ];

        complete_phrases(line, COMMAND_VARIANTS)
    }
}

impl FsCommand {
    fn handle_ls_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        match fs::venusfs::list_files(|name, size| {
            let line = format!("{} ({} bytes)", name, size);
            console.write_line(&line);
        }) {
            Ok(()) => Ok(()),
            Err(err) => {
                print_fs_error(console, err);
                Ok(())
            }
        }
    }

    fn handle_cat_command(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.len() != 2 {
            console.write_line("Usage: fs cat <name>");
            return Ok(());
        }

        let name = args[1];
        let mut data = Vec::new();
        match fs::venusfs::read_file(name, &mut data) {
            Ok(()) => {
                if let Ok(text) = core::str::from_utf8(&data) {
                    console.write_line(text);
                } else {
                    console.write_line("<binary data>");
                }
                Ok(())
            }
            Err(err) => {
                print_fs_error(console, err);
                Ok(())
            }
        }
    }

    fn handle_write_command(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.len() < 3 {
            console.write_line("Usage: fs write <name> <text>");
            return Ok(());
        }

        let name = args[1];
        let body = args[2];
        let full_body = if args.len() > 3 {
            args[2..].join(" ")
        } else {
            String::from(body)
        };

        match fs::venusfs::write_file(name, full_body.as_bytes()) {
            Ok(()) => {
                console.write_line("File written successfully");
                Ok(())
            }
            Err(err) => {
                print_fs_error(console, err);
                Ok(())
            }
        }
    }

    fn handle_delete_command(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.len() != 2 {
            console.write_line("Usage: fs delete <name>");
            return Ok(());
        }

        let name = args[1];
        match fs::venusfs::delete_file(name) {
            Ok(()) => {
                console.write_line("File deleted successfully");
                Ok(())
            }
            Err(err) => {
                print_fs_error(console, err);
                Ok(())
            }
        }
    }

    fn handle_format_command(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        match fs::venusfs::format() {
            Ok(()) => {
                console.write_line("File system formatted successfully");
                Ok(())
            }
            Err(err) => {
                print_fs_error(console, err);
                Ok(())
            }
        }
    }
}

fn print_fs_error(console: &ConsoleClient, err: fs::venusfs::FsError) {
    use fs::venusfs::FsError::*;
    let msg = match err {
        Block(_) => "block device I/O error",
        NameTooLong => "file name too long",
        NotFound => "file not found",
        DirectoryFull => "directory full",
        NotInitialized => "filesystem not ready",
        UnsupportedBlockSize => "unsupported block size",
        NoBlockDevice => "no block device available",
        InvalidPath => "invalid path",
        InvalidFileSystem => "filesystem not formatted",
    };
    trace_warn!("[FS] error: {:?}", err);
    console.write_line(msg);
}
