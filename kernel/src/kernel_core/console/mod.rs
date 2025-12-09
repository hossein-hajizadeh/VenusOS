use core::{
    arch::asm,
    hint::spin_loop,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use alloc::string::String;
use x86_64::instructions::interrupts;

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;
const SCROLLBACK_LINES: usize = 256;
const ESC_BUF_LEN: usize = 16;
const INPUT_QUEUE_SIZE: usize = 256;

struct Console {
    row: usize,
    col: usize,
    color: u8,
    current_line: [u8; WIDTH],
    scrollback: [[u8; WIDTH]; SCROLLBACK_LINES],
    scroll_head: usize,
    scroll_count: usize,
    esc_active: bool,
    esc_buf: [u8; ESC_BUF_LEN],
    esc_len: usize,
}

impl Console {
    const fn new() -> Self {
        Self {
            row: 0,
            col: 0,
            color: 0x0F,
            current_line: [b' '; WIDTH],
            scrollback: [[b' '; WIDTH]; SCROLLBACK_LINES],
            scroll_head: 0,
            scroll_count: 0,
            esc_active: false,
            esc_buf: [0; ESC_BUF_LEN],
            esc_len: 0,
        }
    }

    fn clear(&mut self) {
        for row in 0..HEIGHT {
            self.clear_row(row);
        }
        self.set_position(0, 0);
        self.current_line = [b' '; WIDTH];
    }

    fn clear_row(&mut self, row: usize) {
        if row >= HEIGHT {
            return;
        }
        for col in 0..WIDTH {
            self.write_cell(row, col, b' ');
        }
        if row == self.row {
            self.current_line = [b' '; WIDTH];
        }
    }

    fn write_str(&mut self, s: &str) {
        for byte in s.bytes() {
            self.write_byte(byte);
        }
    }

    fn write_byte(&mut self, byte: u8) {
        if self.esc_active {
            if self.process_escape(byte) {
                self.esc_active = false;
                self.esc_len = 0;
            }
            return;
        }

        match byte {
            b'\x1b' => {
                self.esc_active = true;
                self.esc_len = 0;
            }
            b'\n' => self.newline(),
            b'\r' => {
                self.col = 0;
            }
            b'\x08' | 0x7F => self.backspace(),
            b'\t' => {
                let next_tab = ((self.col / 4) + 1) * 4;
                while self.col < next_tab {
                    self.write_byte(b' ');
                }
            }
            byte if byte.is_ascii() => {
                self.record_char(byte);
                self.write_cell(self.row, self.col, byte);
                self.advance();
            }
            _ => {}
        }
    }

    fn process_escape(&mut self, byte: u8) -> bool {
        if self.esc_len < ESC_BUF_LEN {
            self.esc_buf[self.esc_len] = byte;
            self.esc_len += 1;
        }

        if byte.is_ascii_alphabetic() {
            self.execute_escape();
            return true;
        }
        false
    }

    fn execute_escape(&mut self) {
        if self.esc_len == 0 {
            return;
        }

        if self.esc_buf[0] != b'[' {
            return;
        }

        let command = self.esc_buf[self.esc_len - 1];
        let params = &self.esc_buf[1..self.esc_len - 1];

        match command {
            b'J' => {
                let mode = parse_param(params).unwrap_or(0);
                if mode == 2 {
                    self.clear();
                } else if mode == 0 {
                    self.clear_to_end_of_screen();
                }
            }
            b'K' => {
                self.clear_to_line_end();
            }
            b'H' | b'f' => {
                let (row, col) = parse_row_col(params);
                self.set_position(row, col);
            }
            _ => {}
        }
    }

    fn newline(&mut self) {
        self.commit_line();
        self.col = 0;
        self.row += 1;
        if self.row >= HEIGHT {
            self.scroll_up();
            self.row = HEIGHT - 1;
        }
        self.current_line = [b' '; WIDTH];
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = WIDTH - 1;
        }
        self.write_cell(self.row, self.col, b' ');
        if self.col < WIDTH {
            self.current_line[self.col] = b' ';
        }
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
        self.current_line = [b' '; WIDTH];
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

    fn record_char(&mut self, byte: u8) {
        if self.col < WIDTH {
            self.current_line[self.col] = byte;
        }
    }

    fn commit_line(&mut self) {
        self.scrollback[self.scroll_head] = self.current_line;
        self.scroll_head = (self.scroll_head + 1) % SCROLLBACK_LINES;
        if self.scroll_count < SCROLLBACK_LINES {
            self.scroll_count += 1;
        }
    }

    fn clear_to_line_end(&mut self) {
        for col in self.col..WIDTH {
            self.write_cell(self.row, col, b' ');
            self.current_line[col] = b' ';
        }
    }

    fn clear_to_end_of_screen(&mut self) {
        self.clear_to_line_end();
        for row in self.row + 1..HEIGHT {
            self.clear_row(row);
        }
    }
}

fn parse_param(params: &[u8]) -> Option<usize> {
    if params.is_empty() {
        return None;
    }
    let mut value = 0usize;
    for &b in params {
        if b < b'0' || b > b'9' {
            return None;
        }
        value = value * 10 + (b - b'0') as usize;
    }
    Some(value)
}

fn parse_row_col(params: &[u8]) -> (usize, usize) {
    if params.is_empty() {
        return (0, 0);
    }
    let mut split = params.splitn(2, |&b| b == b';');
    let row_bytes = split.next().unwrap_or(&[]);
    let col_bytes = split.next().unwrap_or(&[]);

    let row = parse_param(row_bytes).unwrap_or(1).saturating_sub(1);
    let col = parse_param(col_bytes).unwrap_or(1).saturating_sub(1);
    (row.min(HEIGHT - 1), col.min(WIDTH - 1))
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
        let byte = read_input_char_blocking();
        match byte {
            b'\n' => {
                with_console(|console| console.write_byte(b'\n'));
                break;
            }
            b'\x08' | 0x7F => {
                if buf.pop().is_some() {
                    with_console(|console| console.write_byte(b'\x08'));
                }
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                buf.push(byte as char);
                with_console(|console| console.write_byte(byte));
            }
            _ => {}
        }
    }
    buf
}

fn read_into(buffer: &mut [u8]) -> usize {
    let mut len = 0usize;
    loop {
        let byte = read_input_char_blocking();
        match byte {
            b'\n' => {
                with_console(|console| console.write_byte(b'\n'));
                break;
            }
            b'\x08' | 0x7F => {
                if len > 0 {
                    len -= 1;
                    with_console(|console| console.write_byte(b'\x08'));
                }
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                if len < buffer.len() {
                    buffer[len] = byte;
                    len += 1;
                    with_console(|console| console.write_byte(byte));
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

const fn normalize_byte(byte: u8) -> u8 {
    match byte {
        b'\r' => b'\n',
        _ => byte,
    }
}

pub fn push_input_char(byte: u8) {
    let normalized = normalize_byte(byte);
    input_enqueue(normalized);
}

fn read_input_char_blocking() -> u8 {
    loop {
        if let Some(byte) = input_dequeue() {
            return byte;
        }
        interrupts::enable_and_hlt();
    }
}

static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
static mut INPUT_BUFFER: [u8; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
static mut INPUT_HEAD: usize = 0;
static mut INPUT_TAIL: usize = 0;

fn input_enqueue(byte: u8) {
    with_input_queue(|head, tail, buffer| {
        let next = (*head + 1) % INPUT_QUEUE_SIZE;
        if next != *tail {
            buffer[*head] = byte;
            *head = next;
        }
    });
}

fn input_dequeue() -> Option<u8> {
    let mut result = None;
    with_input_queue(|head, tail, buffer| {
        if *tail != *head {
            result = Some(buffer[*tail]);
            *tail = (*tail + 1) % INPUT_QUEUE_SIZE;
        }
    });
    result
}

fn with_input_queue<F>(f: F)
where
    F: FnOnce(&mut usize, &mut usize, &mut [u8; INPUT_QUEUE_SIZE]),
{
    while INPUT_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        spin_loop();
    }

    unsafe {
        f(&mut INPUT_HEAD, &mut INPUT_TAIL, &mut INPUT_BUFFER);
    }

    INPUT_LOCK.store(false, Ordering::Release);
}
