//! top: the running programs, and how much of the CPU and the memory each one uses.
//!
//! ```text
//! top              a new picture every second; q stops
//! top | head -n 5  not on a screen: one picture, as plain text
//! ```
//!
//! Everything comes from `/proc`, in Linux's format, so this also runs on Linux.
use std::collections::HashMap;
use std::io::{self, Write};
use std::time::{Duration, Instant};
use std::{fs, thread};

/// `/proc` counts CPU time in hundredths of a second.
const TICKS_PER_SECOND: u64 = 100;
const PAGE_KB: u64 = 4;
const BAR_WIDTH: usize = 40;

struct Program {
    pid: u32,
    name: String,
    state: char,
    ticks: u64,
    memory_kb: u64,
}

/// One reading of `/proc`.
struct Sample {
    when: Instant,
    /// Ticks spent in programs, and all ticks.
    busy: u64,
    total: u64,
    programs: Vec<Program>,
}

impl Sample {
    fn take() -> Self {
        let (busy, total) = cpu_ticks().unwrap_or((0, 0));
        let programs = fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .filter_map(read_program)
            .collect();
        Sample {
            when: Instant::now(),
            busy,
            total,
            programs,
        }
    }
}

/// The first line of `/proc/stat`: user, nice, system, idle, iowait ...
fn cpu_ticks() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    let fields: Vec<u64> = text
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .filter_map(|field| field.parse().ok())
        .collect();
    let total: u64 = fields.iter().sum();
    let idle: u64 = fields.iter().skip(3).take(2).sum();
    Some((total - idle, total))
}

fn read_program(pid: u32) -> Option<Program> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name is in brackets and may hold spaces and brackets itself.
    let (start, rest) = text.rsplit_once(')')?;
    let (_, name) = start.split_once('(')?;
    // `fields[0]` is field 3 of the line, the state.
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let number = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
    Some(Program {
        pid,
        name: name.rsplit('/').next().unwrap_or(name).to_string(),
        state: fields.first()?.chars().next()?,
        ticks: number(14)? + number(15)?,
        memory_kb: number(24)? * PAGE_KB,
    })
}

/// All memory and the used part, in kB.
fn memory() -> (u64, u64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let value = |name: &str| -> u64 {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    let total = value("MemTotal:");
    (total, total.saturating_sub(value("MemFree:")))
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    (part as f64 * 100.0 / whole as f64).min(100.0)
}

fn megabytes(kb: u64) -> String {
    format!("{:.1} MB", kb as f64 / 1024.0)
}

fn bar(percent: f64, colour: u8) -> String {
    let full = (percent / 100.0 * BAR_WIDTH as f64).round() as usize;
    format!(
        "[\x1b[{colour}m{}\x1b[m{}]",
        "|".repeat(full),
        " ".repeat(BAR_WIDTH - full)
    )
}

/// The picture: what changed from `old` to `new`, in at most `rows` lines.
fn picture(old: &Sample, new: &Sample, rows: usize) -> Vec<String> {
    let total = new.total.saturating_sub(old.total);
    let cpu = percent(new.busy.saturating_sub(old.busy), total);
    let (memory_all, memory_used) = memory();
    let up = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| text.split('.').next()?.parse::<u64>().ok())
        .unwrap_or(0);

    let mut lines = vec![
        format!(
            "\x1b[1mtop\x1b[m   up {}:{:02}:{:02}   programs: {}",
            up / 3600,
            up / 60 % 60,
            up % 60,
            new.programs.len()
        ),
        String::new(),
        format!("CPU  {} {:5.1} %", bar(cpu, 32), cpu),
        format!(
            "Mem  {} {} of {}",
            bar(percent(memory_used, memory_all), 36),
            megabytes(memory_used),
            megabytes(memory_all)
        ),
        String::new(),
        format!(
            "\x1b[7m{:>5}  {}  {:>6}  {:>9}  {:>10}  {:<24}\x1b[m",
            "PID", "S", "%CPU", "TIME", "MEMORY", "PROGRAM"
        ),
    ];

    let before: HashMap<u32, u64> = old.programs.iter().map(|p| (p.pid, p.ticks)).collect();
    let mut programs: Vec<(f64, &Program)> = new
        .programs
        .iter()
        .map(|program| {
            let start = before.get(&program.pid).copied().unwrap_or(0);
            (percent(program.ticks.saturating_sub(start), total), program)
        })
        .collect();
    programs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.pid.cmp(&b.1.pid)));
    for (cpu, program) in programs {
        let seconds = program.ticks / TICKS_PER_SECOND;
        let time = format!(
            "{}:{:02}.{:02}",
            seconds / 60,
            seconds % 60,
            program.ticks % TICKS_PER_SECOND
        );
        lines.push(format!(
            "{:>5}  {}  {:>6.1}  {:>9}  {:>10}  {}",
            program.pid,
            program.state,
            cpu,
            time,
            megabytes(program.memory_kb),
            program.name
        ));
    }
    lines.truncate(rows);
    lines
}

/// The text without its colours.
fn plain(text: &str) -> String {
    let mut parts = text.split("\x1b[");
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        out.push_str(part.split_once('m').map_or("", |(_, rest)| rest));
    }
    out
}

fn main() {
    let mut old = Sample::take();
    let terminal = unsafe { libc::isatty(0) == 1 && libc::isatty(1) == 1 };
    if !terminal {
        thread::sleep(Duration::from_secs(1));
        let mut out = io::stdout().lock();
        for line in picture(&old, &Sample::take(), usize::MAX) {
            if writeln!(out, "{}", plain(&line)).is_err() {
                return;
            }
        }
        return;
    }

    let saved = raw_mode();
    // The first picture comes soon, the others a second apart.
    let mut wait = Duration::from_millis(300);
    print!("\x1b[2J");
    loop {
        let key = key_within(wait.saturating_sub(old.when.elapsed()));
        if matches!(key, Some(b'q' | b'Q' | 3 | 27)) {
            break;
        }
        if old.when.elapsed() < wait {
            continue;
        }
        let new = Sample::take();
        let mut text = String::from("\x1b[H");
        for line in picture(&old, &new, screen_rows() - 1) {
            text.push_str(&line);
            text.push_str("\x1b[K\r\n");
        }
        text.push_str("\x1b[J");
        print!("{text}");
        let _ = io::stdout().flush();
        old = new;
        wait = Duration::from_secs(1);
    }
    if let Some(saved) = saved {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &saved) };
    }
}

/// The height of the terminal in rows (25 if it does not say).
fn screen_rows() -> usize {
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut size) } == 0;
    if ok && size.ws_row > 1 {
        size.ws_row as usize
    } else {
        25
    }
}

/// Switch the terminal to single keys without echo; returns the old settings to put back.
fn raw_mode() -> Option<libc::termios> {
    let mut settings: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(0, &mut settings) } != 0 {
        return None;
    }
    let saved = settings;
    // Ctrl+C comes as a key too, so that the settings are always put back.
    settings.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
    settings.c_cc[libc::VMIN] = 0;
    settings.c_cc[libc::VTIME] = 0;
    unsafe { libc::tcsetattr(0, libc::TCSANOW, &settings) };
    Some(saved)
}

/// The key typed within `time`, if any.
fn key_within(time: Duration) -> Option<u8> {
    let mut input = libc::pollfd {
        fd: 0,
        events: libc::POLLIN,
        revents: 0,
    };
    let ready = unsafe { libc::poll(&mut input, 1, time.as_millis() as libc::c_int) };
    let mut key = 0u8;
    let read = ready == 1 && unsafe { libc::read(0, (&raw mut key).cast(), 1) } == 1;
    read.then_some(key)
}
