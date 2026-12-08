//! more: show a long text one screen at a time.
//!
//! ```text
//! fs ls /media/cdrom1/apps | more
//! more notes.txt
//! ```
//!
//! Space shows the next screen, Enter the next line, q stops. The text comes from the input
//! (a pipe) or a file, so the keys are read from the terminal itself, `/dev/tty`, in raw mode.
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::{env, process};

fn main() {
    let input: Box<dyn BufRead> = match env::args().nth(1) {
        Some(path) => match fs::File::open(&path) {
            Ok(file) => Box::new(BufReader::new(file)),
            Err(err) => {
                eprintln!("more: {}: {}", path, err);
                process::exit(1);
            }
        },
        None => Box::new(io::stdin().lock()),
    };
    let mut out = io::stdout().lock();
    let tty = File::options().read(true).write(true).open("/dev/tty");
    // Not on a screen (`more | wc`), or no terminal: just pass the text on.
    let (Ok(mut tty), true) = (tty, unsafe { libc::isatty(1) } == 1) else {
        for line in input.lines().map_while(Result::ok) {
            let _ = writeln!(out, "{}", line);
        }
        return;
    };

    let page = screen_rows(&tty).saturating_sub(1).max(1);
    let saved = raw_mode(&tty);
    let mut left = page;
    for line in input.lines().map_while(Result::ok) {
        if left == 0 {
            let _ = write!(out, "\x1b[7m--More-- (space, Enter, q)\x1b[m");
            let _ = out.flush();
            let mut key = [0u8; 1];
            let _ = tty.read(&mut key);
            let _ = write!(out, "\r\x1b[K");
            match key[0] {
                b'q' | b'Q' => break,
                b'\r' | b'\n' => left = 1,
                _ => left = page,
            }
        }
        let _ = writeln!(out, "{}", line);
        left -= 1;
    }
    let _ = out.flush();
    if let Some(saved) = saved {
        unsafe { libc::tcsetattr(tty.as_raw_fd(), libc::TCSANOW, &saved) };
    }
}

/// The height of the terminal in rows (25 if it does not say).
fn screen_rows(tty: &File) -> usize {
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(tty.as_raw_fd(), libc::TIOCGWINSZ, &mut size) } == 0;
    if ok && size.ws_row > 0 {
        size.ws_row as usize
    } else {
        25
    }
}

/// Switch the terminal to single keys without echo; returns the old settings to put back.
fn raw_mode(tty: &File) -> Option<libc::termios> {
    let fd = tty.as_raw_fd();
    let mut settings: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut settings) } != 0 {
        return None;
    }
    let saved = settings;
    settings.c_lflag &= !(libc::ICANON | libc::ECHO);
    settings.c_cc[libc::VMIN] = 1;
    settings.c_cc[libc::VTIME] = 0;
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &settings) };
    Some(saved)
}
