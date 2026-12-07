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
        "File commands: ls, cat, write, copy, move, rename, delete, mkdir, rmdir, format"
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
            ["delete" | "rm", path] => report(console, fs::delete_file(path), "File deleted"),
            ["mkdir", path] => report(console, fs::make_dir(path), "Folder made"),
            ["rmdir", path] => report(console, fs::remove_dir(path), "Folder removed"),
            ["copy" | "cp", from, to] => copy(from, to, console),
            ["move" | "mv" | "cut", from, to] => {
                let to = target_path(from, to);
                report(console, fs::rename(from, &to), &format!("Moved to {}", to));
            }
            ["rename", from, new_name] => {
                let to = rename_target(from, new_name);
                report(
                    console,
                    fs::rename(from, &to),
                    &format!("Renamed to {}", to),
                );
            }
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
                console.write_line("  fs mkdir <path>        - make an empty folder on the disk");
                console.write_line("  fs rmdir <path>        - remove an empty folder");
                console.write_line(
                    "  fs copy <from> <to>    - copy a file to the disk (also from a CD)",
                );
                console
                    .write_line("  fs move <from> <to>    - move a file on the disk (also: cut)");
                console.write_line("  fs rename <path> <new> - rename a file in its folder");
                console
                    .write_line("  <to> can be a folder: fs copy /cdrom1/apps/primes.elf /apps/");
                console.write_line("  fs format              - format the disk");
            }
        }
        Ok(())
    }

    fn complete(&self, line: &str) -> Option<String> {
        const COMMAND_VARIANTS: &[&str] = &[
            "fs format",
            "fs delete",
            "fs mkdir",
            "fs rmdir",
            "fs copy /cdrom/apps/fib.elf /apps/",
            "fs move",
            "fs rename",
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

fn copy(from: &str, to: &str, console: &ConsoleClient) {
    let to = target_path(from, to);
    match fs::copy_file(from, &to) {
        Ok(bytes) => console.write_line(&format!("Copied {} bytes to {}", bytes, to)),
        Err(err) => print_error(console, from, err),
    }
}

/// `to` ending in `/` or naming a folder means "into that folder, same file name".
pub(super) fn target_path(from: &str, to: &str) -> String {
    if to.ends_with('/') || fs::is_dir(to) {
        format!("{}/{}", to.trim_end_matches('/'), fs::file_name(from))
    } else {
        String::from(to)
    }
}

/// `fs rename /apps/a.elf b.elf` keeps the folder: the new path is `/apps/b.elf`.
fn rename_target(from: &str, new_name: &str) -> String {
    if new_name.contains('/') {
        return String::from(new_name);
    }
    match from.trim_end_matches('/').rsplit_once('/') {
        Some((folder, _)) => format!("{}/{}", folder, new_name),
        None => String::from(new_name),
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
        fs::Error::NotEmpty => "the folder is not empty",
        fs::Error::Disk(FsError::Block(_)) => "disk I/O error",
        fs::Error::Disk(FsError::NameTooLong) => "file name too long",
        fs::Error::Disk(FsError::NotFound) | fs::Error::Cdrom(IsoError::NotFound) => {
            "file not found"
        }
        fs::Error::Disk(FsError::DirectoryFull) => "directory full",
        fs::Error::Disk(FsError::InvalidFileSystem) => "disk not formatted (fs format)",
        fs::Error::Disk(FsError::NoBlockDevice) => "no disk",
        fs::Error::Disk(FsError::AlreadyExists) => "a file with that name already exists",
        fs::Error::Disk(FsError::DiskFull) => "disk full",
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
