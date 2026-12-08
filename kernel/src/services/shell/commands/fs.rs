use crate::{
    fs,
    services::{
        console::ConsoleClient,
        shell::{
            completion::complete_phrases,
            cwd,
            registry::{CommandHandler, CommandResult},
        },
    },
    trace_debug,
};
use alloc::{format, string::String};

/// File commands. Every path is in the one tree (the disk at `/`, the CDs at `/media/cdromN`,
/// `/dev`, `/proc`, `/tmp`); a path that does not start with `/` starts at the current folder.
/// The commands that take paths take any number of them (`fs delete *.txt`).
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
            ["ls"] => ls(".", false, console),
            ["ls", paths @ ..] => {
                for path in paths {
                    ls(path, paths.len() > 1, console);
                }
            }
            ["cat", paths @ ..] if !paths.is_empty() => {
                for path in paths {
                    cat(path, console);
                }
            }
            ["write" | "w", path, words @ ..] if !words.is_empty() => {
                let text: String = words.join(" ");
                report(
                    console,
                    path,
                    fs::write_file(&cwd::absolute(path), text.as_bytes()),
                    "File written",
                );
            }
            ["delete" | "rm", paths @ ..] if !paths.is_empty() => {
                for path in paths {
                    let done = format!("Deleted {}", path);
                    report(console, path, fs::delete_file(&cwd::absolute(path)), &done);
                }
            }
            ["mkdir", paths @ ..] if !paths.is_empty() => {
                for path in paths {
                    let done = format!("Made folder {}", path);
                    report(console, path, fs::make_dir(&cwd::absolute(path)), &done);
                }
            }
            ["rmdir", paths @ ..] if !paths.is_empty() => {
                for path in paths {
                    let done = format!("Removed folder {}", path);
                    report(console, path, fs::remove_dir(&cwd::absolute(path)), &done);
                }
            }
            ["copy" | "cp", from @ .., to] if !from.is_empty() => {
                if many_into_file(from, to, console) {
                    return Ok(());
                }
                for path in from {
                    copy(path, to, console);
                }
            }
            ["move" | "mv" | "cut", from @ .., to] if !from.is_empty() => {
                if many_into_file(from, to, console) {
                    return Ok(());
                }
                for path in from {
                    let target = target_path(path, to);
                    let done = format!("Moved {} to {}", path, target);
                    let result = fs::rename(&cwd::absolute(path), &target);
                    report(console, path, result, &done);
                }
            }
            ["rename", from, new_name] => {
                let to = rename_target(&cwd::absolute(from), new_name);
                let result = fs::rename(&cwd::absolute(from), &to);
                report(console, from, result, &format!("Renamed to {}", to));
            }
            ["format"] => report(
                console,
                "",
                fs::venusfs::format().map_err(fs::Error::from),
                "Disk formatted",
            ),
            _ => {
                console.write_line("File commands (paths start at the current folder, see cd):");
                console.write_line("  fs ls [path...]          - list folders (default: here)");
                console.write_line("  fs cat <path...>         - print text files");
                console.write_line("  fs write <path> <text>   - write a file");
                console.write_line("  fs delete <path...>      - delete files (fs delete *.txt)");
                console.write_line("  fs mkdir <path...>       - make empty folders");
                console.write_line("  fs rmdir <path...>       - remove empty folders");
                console.write_line("  fs copy <from...> <to>   - copy files (also from a CD)");
                console.write_line("  fs move <from...> <to>   - move files (also: cut)");
                console.write_line("  fs rename <path> <new>   - rename a file in its folder");
                console.write_line("  <to> can be a folder: fs copy /media/cdrom/apps/*.elf /apps");
                console.write_line("  fs format                - format the disk");
                console.write_line("Places: / disk, /media/cdrom0 /media/cdrom1 CDs (/media/cdrom");
                console.write_line("  = cdrom0), /tmp in memory, /dev devices, /proc system info.");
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
            "fs copy /media/cdrom/apps/fib.elf /apps/",
            "fs move",
            "fs rename",
            "fs write a.txt this is a test",
            "fs ls /media/cdrom/apps",
            "fs cat /media/cdrom/readme.txt",
            "fs cat /proc/mounts",
        ];

        complete_phrases(line, COMMAND_VARIANTS)
    }
}

/// `cd [path]`: change the current folder (`cd` alone goes to `/`, `cd ..` one up).
pub struct CdCommand;

impl CommandHandler for CdCommand {
    fn name(&self) -> &'static str {
        "cd"
    }

    fn description(&self) -> &'static str {
        "Change the current folder: cd <path>, cd .., cd (to /)"
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        let path = args.first().copied().unwrap_or("/");
        if let Err(err) = cwd::change(path) {
            print_error(console, path, err);
        }
        Ok(())
    }
}

/// `pwd`: print the current folder.
pub struct PwdCommand;

impl CommandHandler for PwdCommand {
    fn name(&self) -> &'static str {
        "pwd"
    }

    fn description(&self) -> &'static str {
        "Print the current folder"
    }

    fn execute(&self, _args: &[&str], console: &ConsoleClient) -> CommandResult {
        console.write_line(&cwd::current());
        Ok(())
    }
}

/// The usual short names, as in Unix: `ls`, `cp`, `mv`, `rm`, `mkdir` and `rmdir` are `fs ls`,
/// `fs copy` and so on. `cat` is a program (`rust_apps/src/bin/cat.rs`), because it also reads
/// stdin, which a built-in command cannot.
pub struct FileShortcut {
    name: &'static str,
    fs_command: &'static str,
    usage: &'static str,
}

impl FileShortcut {
    pub const ALL: [FileShortcut; 6] = [
        FileShortcut::new(
            "ls",
            "ls",
            "ls [path...]           list folders (default: here)",
        ),
        FileShortcut::new("cp", "copy", "cp <from...> <to>      copy files"),
        FileShortcut::new("mv", "move", "mv <from...> <to>      move files"),
        FileShortcut::new("rm", "delete", "rm <path...>           delete files"),
        FileShortcut::new(
            "mkdir",
            "mkdir",
            "mkdir <path...>        make empty folders",
        ),
        FileShortcut::new(
            "rmdir",
            "rmdir",
            "rmdir <path...>        remove empty folders",
        ),
    ];

    const fn new(name: &'static str, fs_command: &'static str, usage: &'static str) -> Self {
        Self {
            name,
            fs_command,
            usage,
        }
    }
}

impl CommandHandler for FileShortcut {
    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> &'static str {
        self.usage
    }

    fn execute(&self, args: &[&str], console: &ConsoleClient) -> CommandResult {
        if args.is_empty() && self.name != "ls" {
            console.write_line(&format!("Usage: {}", self.usage));
            return Ok(());
        }
        let mut fs_args = alloc::vec![self.fs_command];
        fs_args.extend_from_slice(args);
        FsCommand.execute(&fs_args, console)
    }
}

/// Several files cannot go into one file: the last name must be a folder.
fn many_into_file(from: &[&str], to: &str, console: &ConsoleClient) -> bool {
    if from.len() > 1 && !fs::is_dir(&cwd::absolute(to)) {
        console.write_line(&format!(
            "{}: not a folder (needed for more than one file)",
            to
        ));
        return true;
    }
    false
}

fn ls(path: &str, with_title: bool, console: &ConsoleClient) {
    let folder = cwd::absolute(path);
    match fs::stat(&folder) {
        Ok(stat) if stat.kind != fs::Kind::Dir => {
            // A file: show it, as `ls` does on Linux.
            console.write_line(&format!("{:<24} {} bytes", path, stat.size));
            return;
        }
        Err(err) => return print_error(console, path, err),
        Ok(_) => {}
    }
    match fs::list_dir(&folder) {
        Ok(mut entries) => {
            if with_title {
                console.write_line(&format!("{}:", path));
            }
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            for entry in entries {
                if entry.is_dir {
                    let mounted = fs::mount_kind(&fs::join(&folder, &entry.name));
                    match mounted {
                        Some(kind) => {
                            let name = format!("{}/", entry.name);
                            console.write_line(&format!("{:<24} ({})", name, kind));
                        }
                        None => console.write_line(&format!("{}/", entry.name)),
                    }
                } else {
                    console.write_line(&format!("{:<24} {} bytes", entry.name, entry.size));
                }
            }
        }
        Err(err) => print_error(console, path, err),
    }
}

fn cat(path: &str, console: &ConsoleClient) {
    match fs::read_file(&cwd::absolute(path)) {
        Ok(data) => match core::str::from_utf8(&data) {
            Ok(text) => {
                console.write(text);
                // Keep the next prompt on a line of its own.
                if !text.is_empty() && !text.ends_with('\n') {
                    console.write_line("");
                }
            }
            Err(_) => console.write_line(&format!("<binary file, {} bytes>", data.len())),
        },
        Err(err) => print_error(console, path, err),
    }
}

fn copy(from: &str, to: &str, console: &ConsoleClient) {
    let target = target_path(from, to);
    match fs::copy_file(&cwd::absolute(from), &target) {
        Ok(bytes) => console.write_line(&format!("Copied {} bytes to {}", bytes, target)),
        Err(err) => print_error(console, from, err),
    }
}

/// The full path to copy or move `from` to: `to` ending in `/` or naming a folder means "into
/// that folder, same file name".
pub(super) fn target_path(from: &str, to: &str) -> String {
    let to_path = cwd::absolute(to);
    if to.ends_with('/') || fs::is_dir(&to_path) {
        fs::join(&to_path, fs::file_name(from))
    } else {
        to_path
    }
}

/// `fs rename /apps/a.elf b.elf` keeps the folder: the new path is `/apps/b.elf`.
fn rename_target(from: &str, new_name: &str) -> String {
    if new_name.contains('/') {
        return cwd::absolute(new_name);
    }
    fs::join(fs::parent(from), new_name)
}

fn report(console: &ConsoleClient, path: &str, result: Result<(), fs::Error>, done: &str) {
    match result {
        Ok(()) => console.write_line(done),
        Err(err) => print_error(console, path, err),
    }
}

pub(super) fn print_error(console: &ConsoleClient, path: &str, err: fs::Error) {
    use fs::Error;
    let msg = match err {
        Error::NotFound => "no such file or folder",
        Error::NotADirectory => "not a folder",
        Error::IsADirectory => "is a folder",
        Error::AlreadyExists => "already exists",
        Error::NotEmpty => "the folder is not empty",
        Error::ReadOnly => "read-only (a CD, /proc, or a mount point)",
        Error::NoSpace => "no room left",
        Error::NameTooLong => "name too long",
        Error::TooManyFiles => "the disk's file table is full",
        Error::NotFormatted => "disk not formatted (fs format)",
        Error::NoDevice => "no disk or no CD",
        Error::CrossDevice => "cannot move between disks (copy, then delete)",
        Error::Io => "read or write error",
    };
    trace_debug!("[FS] {}: {:?}", path, err);
    if path.is_empty() {
        console.write_line(msg);
    } else {
        console.write_line(&format!("{}: {}", path, msg));
    }
}
