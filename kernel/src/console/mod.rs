use core::{
    arch::asm,
    hint::spin_loop,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use alloc::string::String;

use crate::drivers::keyboard;

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;

struct Console {
    row: usize,
    col: usize,
    color: u8,
}

impl Console {
    const fn new() -> Self {
        Self {
            row: 0,
            col: 0,
            color: 0x0F,
        }
    }

    fn clear(&mut self) {
        for row in 0..HEIGHT {
            self.clear_row(row);
        }
        self.set_position(0, 0);
    }

    fn clear_row(&mut self, row: usize) {
        if row >= HEIGHT {
            return;
        }
        for col in 0..WIDTH {
            self.write_cell(row, col, b' ');
        }
    }

    fn write_str(&mut self, s: &str) {
        for byte in s.bytes() {
            self.write_byte(byte);
        }
    }

    fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n' => self.newline(),
            b'\x08' => self.backspace(),
            byte => {
                self.write_cell(self.row, self.col, byte);
                self.advance();
            }
        }
    }

    fn newline(&mut self) {
        self.col = 0;
        self.row += 1;
        if self.row >= HEIGHT {
            self.scroll_up();
            self.row = HEIGHT - 1;
        }
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = WIDTH - 1;
        }
        self.write_cell(self.row, self.col, b' ');
    }

    fn advance(&mut self) {
        self.col += 1;
        if self.col >= WIDTH {
            self.newline();
        }
    }

    fn scroll_up(&mut self) {
        unsafe {
            ptr::copy(VGA_BUFFER.add(WIDTH), VGA_BUFFER, WIDTH * (HEIGHT - 1));
            for col in 0..WIDTH {
                self.write_cell(HEIGHT - 1, col, b' ');
            }
        }
    }

    fn write_str_at(&mut self, row: usize, col: usize, s: &str) {
        for (i, byte) in s.bytes().enumerate() {
            let target_col = col + i;
            if row < HEIGHT && target_col < WIDTH {
                self.write_cell(row, target_col, byte);
            }
        }
    }

    fn write_char_at(&mut self, row: usize, col: usize, ch: char) {
        if row < HEIGHT && col < WIDTH && ch.is_ascii() {
            self.write_cell(row, col, ch as u8);
        }
    }

    fn set_position(&mut self, row: usize, col: usize) {
        self.row = row.min(HEIGHT - 1);
        self.col = col.min(WIDTH - 1);
    }

    fn write_cell(&self, row: usize, col: usize, byte: u8) {
        let entry = ((self.color as u16) << 8) | byte as u16;
        unsafe {
            VGA_BUFFER.add(row * WIDTH + col).write_volatile(entry);
        }
    }

    fn fill_screen(&mut self, byte: u8, color: u8) {
        let entry = ((color as u16) << 8) | byte as u16;
        unsafe {
            for idx in 0..(WIDTH * HEIGHT) {
                VGA_BUFFER.add(idx).write_volatile(entry);
            }
        }
    }

    fn blink(&mut self) {
        self.fill_screen(b' ', 0xF7);
        for _ in 0..5_000_000 {
            unsafe { asm!("nop") };
        }
        self.clear();
    }
}

static LOCK: AtomicBool = AtomicBool::new(false);
static mut CONSOLE: Console = Console::new();

fn with_console<F, R>(f: F) -> R
where
    F: FnOnce(&mut Console) -> R,
{
    while LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        spin_loop();
    }

    let res = f(unsafe { &mut CONSOLE });
    LOCK.store(false, Ordering::Release);
    res
}

pub fn clear() {
    with_console(|c| c.clear());
}

pub fn clear_row(row: usize) {
    with_console(|c| c.clear_row(row));
}

pub fn set_position(row: usize, col: usize) {
    with_console(|c| c.set_position(row, col));
}

pub fn write(s: &str) {
    with_console(|c| c.write_str(s));
}

pub fn write_line(s: &str) {
    with_console(|c| {
        c.write_str(s);
        c.newline();
    });
}

pub fn writeline(s: &str) {
    with_console(|c| {
        if c.col != 0 {
            c.newline();
        }
        c.write_str(s);
        c.newline();
    });
}

pub fn write_str_at(row: usize, col: usize, s: &str) {
    with_console(|c| c.write_str_at(row, col, s));
}

pub fn write_char_at(row: usize, col: usize, ch: char) {
    with_console(|c| c.write_char_at(row, col, ch));
}

pub fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
    write(prompt);
    read_into(buffer)
}

pub fn read_line_owned(prompt: &str) -> String {
    write(prompt);
    let mut buf = String::new();
    loop {
        let ch = keyboard::read_char_blocking();
        match ch {
            '\n' => {
                with_console(|console| console.write_byte(b'\n'));
                break;
            }
            '\x08' => {
                if buf.pop().is_some() {
                    with_console(|console| console.write_byte(b'\x08'));
                }
            }
            c if c.is_ascii() && !c.is_control() => {
                buf.push(c);
                with_console(|console| console.write_byte(c as u8));
            }
            _ => {}
        }
    }
    buf
}

fn read_into(buffer: &mut [u8]) -> usize {
    let mut len = 0usize;
    loop {
        let ch = keyboard::read_char_blocking();
        match ch {
            '\n' => {
                with_console(|console| console.write_byte(b'\n'));
                break;
            }
            '\x08' => {
                if len > 0 {
                    len -= 1;
                    with_console(|console| console.write_byte(b'\x08'));
                }
            }
            c if c.is_ascii() && !c.is_control() => {
                if len < buffer.len() {
                    buffer[len] = c as u8;
                    len += 1;
                    with_console(|console| console.write_byte(c as u8));
                }
            }
            _ => {}
        }
    }
    len
}

pub fn blink() {
    with_console(|c| c.blink());
}
