use crate::{
    fs,
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            registry::{CommandHandler, CommandResult},
        },
    },
    trace_debug,
};
use alloc::{format, string::String};

/// File commands. Paths under `/cdrom` are on the CD (read-only), all others on the disk.
pub struct FsCommand;

impl CommandHandler for FsCommand {
    fn name(&self) -> &'static str {
        "fs"
    }

    fn description(&self) -> &'static str {
        "File commands: ls, cat, write, delete, format (/cdromN/... are CDs)"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        match args {
            ["ls"] => ls("/", console),
            ["ls", path] => ls(path, console),
            ["cat", path] => cat(path, console),
            ["write" | "w", path, words @ ..] if !words.is_empty() => {
                let text: String = words.join(" ");
                report(
                    console,
                    fs::write_file(path, text.as_bytes()),
                    "File written",
                );
            }
            ["delete", path] => report(console, fs::delete_file(path), "File deleted"),
            ["format"] => report(
                console,
                fs::venusfs::format().map_err(fs::Error::Disk),
                "Disk formatted",
            ),
            _ => {
                console.write_line(
                    "File commands (/cdrom0, /cdrom1 ... are CD drives, /cdrom = /cdrom0):",
                );
                console.write_line("  fs ls [path]           - list a folder (default: disk root)");
                console.write_line("  fs cat <path>          - print a text file");
                console.write_line("  fs write <path> <text> - write a file on the disk");
                console.write_line("  fs delete <path>       - delete a file on the disk");
                console.write_line("  fs format              - format the disk");
            }
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        const COMMAND_VARIANTS: &[&str] = &[
            "fs format",
            "fs delete",
            "fs write a.txt this is a test",
            "fs ls /cdrom/apps",
            "fs cat /cdrom/readme.txt",
        ];

        complete_phrases(line, COMMAND_VARIANTS)
    }
}

fn ls(path: &str, console: &ConsoleClient) {
    if path == "/" {
        for (name, (channel, position)) in fs::cdrom_drives() {
            let dir = format!("{}/", name);
            console.write_line(&format!(
                "{:<24} CD drive on IDE {}:{}",
                dir, channel, position
            ));
        }
    }
    match fs::list_dir(path) {
        Ok(entries) => {
            for entry in entries {
                if entry.is_dir {
                    console.write_line(&format!("{}/", entry.name));
                } else {
                    console.write_line(&format!("{:<24} {} bytes", entry.name, entry.size));
                }
            }
        }
        Err(err) => print_error(console, path, err),
    }
}

fn cat(path: &str, console: &ConsoleClient) {
    match fs::read_file(path) {
        Ok(data) => match core::str::from_utf8(&data) {
            Ok(text) => console.write_line(text),
            Err(_) => console.write_line(&format!("<binary file, {} bytes>", data.len())),
        },
        Err(err) => print_error(console, path, err),
    }
}

fn report(console: &ConsoleClient, result: Result<(), fs::Error>, done: &str) {
    match result {
        Ok(()) => console.write_line(done),
        Err(err) => print_error(console, "", err),
    }
}

pub(super) fn print_error(console: &ConsoleClient, path: &str, err: fs::Error) {
    use fs::{iso9660::IsoError, venusfs::FsError};
    let msg = match &err {
        fs::Error::ReadOnly => "the CD is read-only",
        fs::Error::Disk(FsError::Block(_)) => "disk I/O error",
        fs::Error::Disk(FsError::NameTooLong) => "file name too long",
        fs::Error::Disk(FsError::NotFound) | fs::Error::Cdrom(IsoError::NotFound) => {
            "file not found"
        }
        fs::Error::Disk(FsError::DirectoryFull) => "directory full",
        fs::Error::Disk(FsError::InvalidFileSystem) => "disk not formatted (fs format)",
        fs::Error::Disk(FsError::NoBlockDevice) => "no disk",
        fs::Error::Disk(_) => "invalid path",
        fs::Error::Cdrom(IsoError::NoDrive) => "no CD drive",
        fs::Error::Cdrom(IsoError::NotADirectory) => "not a folder",
        fs::Error::Cdrom(IsoError::IsADirectory) => "is a folder",
        fs::Error::Cdrom(_) => "cannot read the CD",
    };
    trace_debug!("[FS] {}: {:?}", path, err);
    if path.is_empty() {
        console.write_line(msg);
    } else {
        console.write_line(&format!("{}: {}", path, msg));
    }
}
