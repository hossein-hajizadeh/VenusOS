//! The terminal for C programs: the keyboard to read from, the screen to write to, and the
//! terminal settings (`termios`) a program can change.
//!
//! A terminal has two ways of reading the keyboard:
//!
//! - **Canonical** (the default): the user types a whole line, with Backspace and the arrow
//!   keys to edit it, and `read` gets it only after Enter. Right for questions and answers.
//! - **Raw**: `read` gets every key as it is pressed, without waiting for Enter and without
//!   showing it on the screen. Games and text editors need this. A program switches with
//!   `tcsetattr` (C) after clearing `ICANON` and `ECHO`, usually through `cfmakeraw`.
//!
//! In raw mode two settings say when `read` returns (`VMIN`, `VTIME` in `c_cc`):
//!
//! | VMIN | VTIME | read returns                                                 |
//! |------|-------|--------------------------------------------------------------|
//! | 0    | 0     | at once, with the keys already typed (maybe none)            |
//! | 0    | t     | as soon as there is a key, or after t tenths of a second     |
//! | n    | 0     | when n keys have come                                        |
//! | n    | t     | when n keys have come, or t tenths after the last key        |
//!
//! Keys that are not letters arrive as a Linux terminal sends them: an arrow key is three bytes,
//! `ESC [ A` (up), `B` (down), `C` (right), `D` (left). The screen understands the same kind of
//! sequences for moving the cursor (see `services::console`).
//!
//! The settings belong to the process and are forgotten when it ends, so a program that stops
//! in raw mode leaves the shell as it was.

use alloc::vec::Vec;

use crate::{
    drivers::timer,
    input::{self, key},
    process, scheduler,
    services::console,
    sync::IrqMutex,
    trace_info,
};

use super::{
    screen::{self, KDGETMODE, KDSETMODE},
    user,
    user::SysResult,
    ENOTTY,
};

// ioctl requests for the terminal (from the Linux <asm/ioctls.h>).
const TCGETS: u64 = 0x5401;
const TCSETS: u64 = 0x5402;
const TCSETSW: u64 = 0x5403;
const TCSETSF: u64 = 0x5404;
const TIOCGWINSZ: u64 = 0x5413;
const TIOCSWINSZ: u64 = 0x5414;

// c_iflag
const ICRNL: u32 = 0o400;
const IXON: u32 = 0o2000;
// c_oflag
const OPOST: u32 = 0o1;
const ONLCR: u32 = 0o4;
// c_cflag: 38400 baud, 8 data bits, receiver on (what a terminal reports; nothing uses it here)
const CFLAG_DEFAULT: u32 = 0o17 | 0o60 | 0o200;
// c_lflag
const ISIG: u32 = 0o1;
const ICANON: u32 = 0o2;
const ECHO: u32 = 0o10;
const ECHOE: u32 = 0o20;
const ECHOK: u32 = 0o40;
const IEXTEN: u32 = 0o100000;
// c_cc indexes
const VINTR: usize = 0;
const VERASE: usize = 2;
const VKILL: usize = 3;
const VEOF: usize = 4;
const VTIME: usize = 5;
const VMIN: usize = 6;
const NCCS: usize = 19;

/// The kernel's `struct termios`: four flag words, the line discipline, then `c_cc`. The C
/// libraries keep a bigger struct but pass this part to the kernel.
const TERMIOS_SIZE: usize = 4 * 4 + 1 + NCCS;

/// The longest line one canonical `read` takes.
const LINE_MAX: usize = 256;

const KEY_CTRL_C: u8 = 0x03;

#[derive(Clone, Copy)]
struct Settings {
    iflag: u32,
    oflag: u32,
    cflag: u32,
    lflag: u32,
    cc: [u8; NCCS],
}

impl Settings {
    /// What a Linux terminal starts with: canonical, echo on, Ctrl+C ends the program.
    const fn default() -> Self {
        let mut cc = [0u8; NCCS];
        cc[VINTR] = KEY_CTRL_C;
        cc[VERASE] = 0x7F;
        cc[VKILL] = 0x15;
        cc[VEOF] = 0x04;
        cc[VMIN] = 1;
        Self {
            iflag: ICRNL | IXON,
            oflag: OPOST | ONLCR,
            cflag: CFLAG_DEFAULT,
            lflag: ISIG | ICANON | ECHO | ECHOE | ECHOK | IEXTEN,
            cc,
        }
    }

    fn to_bytes(self) -> [u8; TERMIOS_SIZE] {
        let mut out = [0u8; TERMIOS_SIZE];
        out[0..4].copy_from_slice(&self.iflag.to_le_bytes());
        out[4..8].copy_from_slice(&self.oflag.to_le_bytes());
        out[8..12].copy_from_slice(&self.cflag.to_le_bytes());
        out[12..16].copy_from_slice(&self.lflag.to_le_bytes());
        // out[16] is the line discipline: 0, the normal one
        out[17..].copy_from_slice(&self.cc);
        out
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let mut cc = [0u8; NCCS];
        cc.copy_from_slice(&bytes[17..TERMIOS_SIZE]);
        Self {
            iflag: word(0),
            oflag: word(4),
            cflag: word(8),
            lflag: word(12),
            cc,
        }
    }

    fn has(&self, lflag: u32) -> bool {
        self.lflag & lflag != 0
    }
}

/// The terminal state of one process.
struct Terminal {
    pid: u16,
    settings: Settings,
    /// Bytes ready for the next `read`: the rest of a line, or the rest of a key's sequence.
    pending: Vec<u8>,
}

static TERMINALS: IrqMutex<Vec<Terminal>> = IrqMutex::new(Vec::new());

/// Forget the terminal settings of a process that ended.
pub fn release_process(pid: u16) {
    TERMINALS.lock().retain(|terminal| terminal.pid != pid);
}

/// Run `f` on the current process's terminal state. Never wait inside `f`: the lock keeps
/// interrupts off.
fn with_terminal<R>(f: impl FnOnce(&mut Terminal) -> R) -> R {
    let pid = process::get_current_pid().unwrap_or(0);
    let mut terminals = TERMINALS.lock();
    let index = match terminals.iter().position(|terminal| terminal.pid == pid) {
        Some(index) => index,
        None => {
            terminals.push(Terminal {
                pid,
                settings: Settings::default(),
                pending: Vec::new(),
            });
            terminals.len() - 1
        }
    };
    f(&mut terminals[index])
}

// READ AND WRITE

/// Read from the keyboard into `out`; returns how many bytes.
pub fn read(out: &mut [u8]) -> usize {
    let settings = with_terminal(|terminal| terminal.settings);
    if settings.has(ICANON) {
        read_line(out, &settings)
    } else {
        read_raw(out, &settings)
    }
}

/// True if a `read` has something to start on: the rest of a line or key sequence, or a key
/// typed and not read yet (`poll`, `select`). In canonical mode the read then waits for the rest
/// of the line: the line is edited while `read` runs, so before that a key is all there is.
pub fn has_input() -> bool {
    with_terminal(|terminal| !terminal.pending.is_empty()) || input::has_input()
}

/// Canonical mode: one line, with its `\n`. If `out` is shorter than the line, the rest comes
/// with the next read. Ctrl+C ends the program, as on Linux (exit code 130 = 128 + SIGINT).
fn read_line(out: &mut [u8], settings: &Settings) -> usize {
    let mut pending = with_terminal(|terminal| core::mem::take(&mut terminal.pending));
    if pending.is_empty() {
        let mut line = [0u8; LINE_MAX];
        let len = console::read_line_plain(&mut line);
        if len == 1 && line[0] == console::LINE_INTERRUPTED {
            if settings.has(ISIG) {
                interrupted();
            }
            pending.push(KEY_CTRL_C);
        } else if len == 1 && line[0] == console::LINE_END_OF_INPUT {
            // Ctrl+D on an empty line: this read returns 0, which a program takes as the end.
            return 0;
        } else {
            pending.extend_from_slice(&line[..len]);
            pending.push(b'\n');
        }
    }
    let n = out.len().min(pending.len());
    out[..n].copy_from_slice(&pending[..n]);
    pending.drain(..n);
    with_terminal(|terminal| terminal.pending = pending);
    n
}

/// What F1 to F12 send (the xterm sequences, which is what Linux programs expect).
const FUNCTION_KEYS: [&[u8]; 12] = [
    b"\x1bOP",
    b"\x1bOQ",
    b"\x1bOR",
    b"\x1bOS",
    b"\x1b[15~",
    b"\x1b[17~",
    b"\x1b[18~",
    b"\x1b[19~",
    b"\x1b[20~",
    b"\x1b[21~",
    b"\x1b[23~",
    b"\x1b[24~",
];

/// Raw mode: keys as they come, as `VMIN` and `VTIME` say (see the table at the top). While
/// it waits, the program sleeps one timer tick at a time, so other tasks run.
fn read_raw(out: &mut [u8], settings: &Settings) -> usize {
    if out.is_empty() {
        return 0;
    }
    let min = (settings.cc[VMIN] as usize).min(out.len());
    let wait_ticks = settings.cc[VTIME] as u64 * 100 / timer::TICK_MS as u64;
    // With VMIN 0 the time counts from the call, otherwise from the last key.
    let mut deadline = (min == 0 && wait_ticks > 0).then(|| timer::ticks() + wait_ticks);
    let mut n = 0;
    loop {
        while n < out.len() {
            let Some(byte) = next_key(settings) else {
                break;
            };
            out[n] = byte;
            n += 1;
            if wait_ticks > 0 {
                deadline = Some(timer::ticks() + wait_ticks);
            }
        }
        let done = if min == 0 {
            n > 0 || wait_ticks == 0
        } else {
            n >= min
        };
        let timed_out = deadline.is_some_and(|at| timer::ticks() >= at);
        if done || timed_out {
            return n;
        }
        scheduler::sleep(1);
    }
}

/// The next byte of input in raw mode, if a key was pressed. Keys are turned into what a Linux
/// terminal sends for them; with `ECHO` set they are shown too.
fn next_key(settings: &Settings) -> Option<u8> {
    if let Some(byte) =
        with_terminal(|terminal| (!terminal.pending.is_empty()).then(|| terminal.pending.remove(0)))
    {
        return Some(byte);
    }
    let key = input::read_key()?;
    if key == KEY_CTRL_C as u16 && settings.has(ISIG) {
        interrupted();
    }
    let byte = key as u8;
    let sequence: &[u8] = match key {
        key::UP => b"\x1b[A",
        key::DOWN => b"\x1b[B",
        key::RIGHT => b"\x1b[C",
        key::LEFT => b"\x1b[D",
        key::HOME => b"\x1b[H",
        key::END => b"\x1b[F",
        key::INSERT => b"\x1b[2~",
        key::DELETE => b"\x1b[3~",
        key::PAGE_UP => b"\x1b[5~",
        key::PAGE_DOWN => b"\x1b[6~",
        k if k >= key::F1 && k < key::F1 + 12 => FUNCTION_KEYS[(k - key::F1) as usize],
        k if k >= 0x100 => return None,
        // Enter sends CR; ICRNL (on unless the program clears it) turns it into LF.
        _ if byte == b'\n' && settings.iflag & ICRNL == 0 => b"\r",
        _ if byte == 0x08 => b"\x7f", // Backspace sends DEL
        _ => core::slice::from_ref(&byte),
    };
    // Echo shows what can be seen: not escape sequences or other control codes.
    let visible = !sequence[0].is_ascii_control() || b"\n\r\t\x7f".contains(&sequence[0]);
    if settings.has(ECHO) && visible {
        write(sequence);
    }
    with_terminal(|terminal| terminal.pending.extend_from_slice(&sequence[1..]));
    Some(sequence[0])
}

fn interrupted() -> ! {
    trace_info!("[LINUX] Ctrl+C: ending the program");
    process::process_exit(130)
}

/// Write bytes to the screen. Text that is not valid UTF-8 is shown as U+FFFD.
pub fn write(bytes: &[u8]) {
    for chunk in bytes.utf8_chunks() {
        console::write(chunk.valid());
        if !chunk.invalid().is_empty() {
            console::write("\u{FFFD}");
        }
    }
}

// SETTINGS

/// `ioctl` on the terminal: read or change the settings (`tcgetattr`, `tcsetattr`), the
/// window size, and text or graphics mode. A C library also asks for the settings to learn
/// whether a file is a terminal (`isatty`); if so, it sends output line by line.
pub fn ioctl(request: u64, arg: u64) -> SysResult<i64> {
    match request {
        TCGETS => {
            let settings = with_terminal(|terminal| terminal.settings);
            user::bytes_mut(arg, TERMIOS_SIZE as u64)?.copy_from_slice(&settings.to_bytes());
        }
        TCSETS | TCSETSW | TCSETSF => {
            let settings = Settings::from_bytes(user::bytes(arg, TERMIOS_SIZE as u64)?);
            if request == TCSETSF {
                // "flush": throw away what was typed but not read yet
                input::discard();
            }
            with_terminal(|terminal| {
                terminal.settings = settings;
                if request == TCSETSF {
                    terminal.pending.clear();
                }
            });
        }
        TIOCGWINSZ => {
            // struct winsize { unsigned short ws_row, ws_col, ws_xpixel, ws_ypixel; }
            let (cols, rows) = console::size();
            let mut size = [0u8; 8];
            size[..2].copy_from_slice(&(rows as u16).to_le_bytes());
            size[2..4].copy_from_slice(&(cols as u16).to_le_bytes());
            user::bytes_mut(arg, 8)?.copy_from_slice(&size);
        }
        KDSETMODE => screen::set_mode(arg)?,
        KDGETMODE => user::bytes_mut(arg, 4)?.copy_from_slice(&screen::mode().to_le_bytes()),
        // The screen has the size it has; accepted and ignored.
        TIOCSWINSZ => {}
        _ => return Err(ENOTTY),
    }
    Ok(0)
}
