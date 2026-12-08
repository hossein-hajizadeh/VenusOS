//! `/proc`: facts about the running system, as text files that are written the moment they are
//! read. Nothing is stored. As on Linux, `cat /proc/uptime` is the easy way for a person or a
//! program to ask the kernel something.
//!
//! | file                 | holds                                                 |
//! |----------------------|-------------------------------------------------------|
//! | `uptime`             | seconds since boot                                    |
//! | `version`            | the kernel's name and version                         |
//! | `meminfo`            | physical memory, all and free                         |
//! | `cpuinfo`            | the processor's maker and model (from `cpuid`)        |
//! | `mounts`             | the mount table: what is mounted where                |
//! | `<pid>/status`       | one process: name, id, the folder it started in       |
//! | `self/status`        | the same for the process that reads it                |

use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use crate::{
    drivers::timer,
    fs::{vfs, vfs::FileSystem, Entry, Error, Stat},
    kernel_core::{memory::frames, process},
};

pub struct ProcFs;

const FILES: [&str; 5] = ["uptime", "version", "meminfo", "cpuinfo", "mounts"];

/// The text of file `path`, or None if there is no such file.
fn contents(path: &str) -> Option<String> {
    let name = path.trim_start_matches('/');
    if let Some((pid, file)) = name.split_once('/') {
        return (file == "status").then(|| process_status(pid)).flatten();
    }
    Some(match name {
        "uptime" => {
            let now = timer::monotonic_time();
            format!("{}.{:02} 0.00\n", now.as_secs(), now.subsec_millis() / 10)
        }
        "version" => format!(
            "VenusOS version {} (x86_64, written in Rust)\n",
            env!("CARGO_PKG_VERSION")
        ),
        "meminfo" => format!(
            "MemTotal:  {:>10} kB\nMemFree:   {:>10} kB\n",
            frames::total_frames() * 4,
            frames::remaining_frames() * 4
        ),
        "cpuinfo" => cpuinfo(),
        "mounts" => {
            let mut text = String::new();
            for (source, point, kind) in vfs::mounts() {
                let mode = match kind {
                    "iso9660" | "procfs" => "ro",
                    _ => "rw",
                };
                text.push_str(&format!("{} {} {} {} 0 0\n", source, point, kind, mode));
            }
            text
        }
        _ => return None,
    })
}

/// `/proc/<pid>/status`; `self` is the process that reads it.
fn process_status(pid: &str) -> Option<String> {
    let pid: u16 = match pid {
        "self" => process::get_current_pid()?,
        number => number.parse().ok()?,
    };
    let (name, cwd) = process::details(pid)?;
    Some(format!("Name:\t{}\nPid:\t{}\nCwd:\t{}\n", name, pid, cwd))
}

/// The processor's maker (`cpuid` leaf 0) and model name (leaves 0x80000002-4).
fn cpuinfo() -> String {
    use core::arch::x86_64::__cpuid;
    let text = |words: &[u32]| -> String {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        String::from_utf8_lossy(&bytes)
            .trim_matches(|c: char| c == '\0' || c == ' ')
            .to_string()
    };
    let leaf0 = unsafe { __cpuid(0) };
    let vendor = text(&[leaf0.ebx, leaf0.edx, leaf0.ecx]);
    let mut model_words = Vec::new();
    if unsafe { __cpuid(0x8000_0000) }.eax >= 0x8000_0004 {
        for leaf in 0x8000_0002..=0x8000_0004u32 {
            let r = unsafe { __cpuid(leaf) };
            model_words.extend_from_slice(&[r.eax, r.ebx, r.ecx, r.edx]);
        }
    }
    format!(
        "vendor_id\t: {}\nmodel name\t: {}\n",
        vendor,
        text(&model_words)
    )
}

/// The folders: `/` and one per process (plus `self`).
fn is_process_dir(name: &str) -> bool {
    name == "self"
        || name
            .parse::<u16>()
            .is_ok_and(|pid| process::details(pid).is_some())
}

impl FileSystem for ProcFs {
    fn kind(&self) -> &'static str {
        "procfs"
    }

    fn stat(&self, path: &str) -> Result<Stat, Error> {
        let name = path.trim_start_matches('/');
        if name.is_empty() || is_process_dir(name) {
            return Ok(Stat::dir(false));
        }
        let text = contents(path).ok_or(Error::NotFound)?;
        Ok(Stat::file(text.len() as u64, false))
    }

    fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let name = path.trim_start_matches('/');
        let file = |name: &str| Entry {
            name: String::from(name),
            is_dir: false,
            size: 0,
        };
        if is_process_dir(name) {
            return Ok(alloc::vec![file("status")]);
        }
        if !name.is_empty() {
            return Err(Error::NotADirectory);
        }
        let mut entries: Vec<Entry> = FILES.iter().map(|name| file(name)).collect();
        entries.push(Entry {
            name: String::from("self"),
            is_dir: true,
            size: 0,
        });
        for pid in process::running_pids() {
            if process::details(pid).is_some() {
                entries.push(Entry {
                    name: pid.to_string(),
                    is_dir: true,
                    size: 0,
                });
            }
        }
        Ok(entries)
    }

    fn read_at(&self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let text = contents(path).ok_or(Error::NotFound)?;
        let bytes = text.as_bytes();
        let start = (offset as usize).min(bytes.len());
        let n = out.len().min(bytes.len() - start);
        out[..n].copy_from_slice(&bytes[start..start + n]);
        Ok(n)
    }
}
