#![no_std]
#![no_main]

// Shares the syscall wrappers with the welcome app.
#[path = "../syscall/mod.rs"]
#[allow(dead_code)]
mod syscall;

use core::panic::PanicInfo;
use syscall::{console, process};

/// Numbers are fixed point: the value times 10 000, so four decimal places and no floating
/// point (user programs are built without SSE).
const SCALE: i128 = 10_000;
/// The largest number calc accepts or shows, 10^15. Products of two such numbers still fit
/// in an i128.
const LIMIT: i128 = 1_000_000_000_000_000 * SCALE;

const USAGE: &str = "write it like 12 + 30, 7 / 2 or * 3";
const TOO_BIG: &str = "the number is too big";

/// A calculator for the four basic operations. It reads lines from the keyboard until the user
/// types an empty line or `q`.
#[export_name = "_start"]
pub extern "C" fn start() -> ! {
    let _ = console::write_line("calc: add, subtract, multiply and divide");
    let _ = console::write_line("  12 + 30   7 / 2   2.5 * 4   (x also multiplies)");
    let _ = console::write_line("  start with an operator to use the last result: * 3");
    let _ = console::write_line("  an empty line or q quits");

    let mut last: i128 = 0;
    let mut line = [0u8; 80];
    loop {
        let _ = console::write("calc> ");
        let text = match console::read_line(&mut line) {
            Ok(text) => text.trim(),
            Err(_) => break,
        };
        if text.is_empty() || text == "q" {
            break;
        }
        match evaluate(text.as_bytes(), last) {
            Ok(value) => {
                last = value;
                let mut buf = [0u8; 48];
                let _ = console::write("= ");
                let _ = console::write_line(format(value, &mut buf));
            }
            Err(message) => {
                let _ = console::write("error: ");
                let _ = console::write_line(message);
            }
        }
    }
    process::exit(0);
}

/// `a op b`, or `op b` to continue from the last result.
fn evaluate(text: &[u8], last: i128) -> Result<i128, &'static str> {
    let full = {
        let mut p = Parser { text, pos: 0 };
        p.number().and_then(|a| {
            let op = p.operator()?;
            let b = p.number()?;
            p.end()?;
            apply(a, op, b)
        })
    };
    if full.is_ok() || !matches!(text.first(), Some(b'+' | b'-' | b'*' | b'/' | b'x')) {
        return full;
    }
    let mut p = Parser { text, pos: 0 };
    let op = p.operator()?;
    let b = p.number()?;
    p.end()?;
    apply(last, op, b)
}

fn apply(a: i128, op: u8, b: i128) -> Result<i128, &'static str> {
    let result = match op {
        b'+' => a + b,
        b'-' => a - b,
        b'*' | b'x' => a * b / SCALE,
        _ => {
            if b == 0 {
                return Err("cannot divide by zero");
            }
            a * SCALE / b
        }
    };
    if result.abs() > LIMIT {
        return Err(TOO_BIG);
    }
    Ok(result)
}

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    /// A number like `42`, `-7`, `2.5` or `.25`. Digits after the fourth decimal place are
    /// ignored.
    fn number(&mut self) -> Result<i128, &'static str> {
        self.skip_spaces();
        let negative = match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                true
            }
            Some(b'+') => {
                self.pos += 1;
                false
            }
            _ => false,
        };
        let mut whole: i128 = 0;
        let mut digits = 0;
        while let Some(d @ b'0'..=b'9') = self.peek() {
            whole = whole * 10 + (d - b'0') as i128;
            if whole * SCALE > LIMIT {
                return Err(TOO_BIG);
            }
            digits += 1;
            self.pos += 1;
        }
        let mut fraction: i128 = 0;
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let mut place = SCALE;
            while let Some(d @ b'0'..=b'9') = self.peek() {
                if place > 1 {
                    place /= 10;
                    fraction += (d - b'0') as i128 * place;
                }
                digits += 1;
                self.pos += 1;
            }
        }
        if digits == 0 {
            return Err(USAGE);
        }
        let value = whole * SCALE + fraction;
        Ok(if negative { -value } else { value })
    }

    fn operator(&mut self) -> Result<u8, &'static str> {
        self.skip_spaces();
        match self.peek() {
            Some(op @ (b'+' | b'-' | b'*' | b'/' | b'x')) => {
                self.pos += 1;
                Ok(op)
            }
            _ => Err(USAGE),
        }
    }

    fn end(&mut self) -> Result<(), &'static str> {
        self.skip_spaces();
        if self.pos == self.text.len() {
            Ok(())
        } else {
            Err(USAGE)
        }
    }
}

/// Write a fixed-point value as text: `42`, `-3.5`, `0.3333`. There is no `format!` in user
/// space, so the digits are filled in from the end of the buffer.
fn format(value: i128, buf: &mut [u8; 48]) -> &str {
    let abs = value.unsigned_abs();
    let mut whole = abs / SCALE as u128;
    let mut fraction = abs % SCALE as u128;
    let mut pos = buf.len();

    if fraction != 0 {
        let mut places = 4;
        while fraction % 10 == 0 {
            fraction /= 10;
            places -= 1;
        }
        for _ in 0..places {
            pos -= 1;
            buf[pos] = b'0' + (fraction % 10) as u8;
            fraction /= 10;
        }
        pos -= 1;
        buf[pos] = b'.';
    }
    loop {
        pos -= 1;
        buf[pos] = b'0' + (whole % 10) as u8;
        whole /= 10;
        if whole == 0 {
            break;
        }
    }
    if value < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    core::str::from_utf8(&buf[pos..]).unwrap_or("?")
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    process::exit(1);
}
