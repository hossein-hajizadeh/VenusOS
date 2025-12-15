// Complete Console Service Implementation
// This file contains all console-related code in one place

use core::{
    arch::asm,
    hint::spin_loop,
    ptr,
    sync::atomic::{AtomicBool, AtomicU16, Ordering},
};
use x86_64::instructions::interrupts;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;

const SCROLLBACK_LINES: usize = 2000;
const ESC_BUF_LEN: usize = 16;
const INPUT_QUEUE_SIZE: usize = 256;

// MODULE INITIALIZATION

pub fn init() -> Result<(), &'static str> {
    keyboard::init();
    service::init().map_err(|_| "Failed to initialize console service")
}

// KEYBOARD DRIVER

mod keyboard {
    use super::*;

    static mut SHIFT: bool = false;
    static mut EXTENDED: bool = false;
    static mut CTRL_PRESSED: bool = false;

    pub fn init() {
        unsafe {
            SHIFT = false;
            EXTENDED = false;
            CTRL_PRESSED = false;
        }
    }

    pub fn handle_interrupt() {
        if let Some(ch) = read_scancode_char() {
            crate::services::console::push_input_char(ch as u8);
        }
    }

    fn read_scancode_char() -> Option<char> {
        if unsafe { inb(STATUS_PORT) & 0x01 } == 0 {
            return None;
        }
        let scancode = unsafe { inb(DATA_PORT) };
        translate_scancode(scancode)
    }

    fn translate_scancode(scancode: u8) -> Option<char> {
        unsafe {
            if scancode == 0xE0 {
                EXTENDED = true;
                return None;
            }

            let is_break = scancode & 0x80 != 0;
            let code = scancode & 0x7F;

            if is_break {
                if code == 0x2A || code == 0x36 {
                    SHIFT = false;
                }
                if code == 0x1D {
                    CTRL_PRESSED = false;
                }
                EXTENDED = false;
                return None;
            } else if code == 0x2A || code == 0x36 {
                SHIFT = true;
                return None;
            } else if code == 0x1D {
                CTRL_PRESSED = true;
                return None;
            }

            // Check for Ctrl+C combination
            if CTRL_PRESSED && code == 0x2E {
                // Ctrl+C detected - send ETX (End of Text) character
                return Some('\x03');
            }

            EXTENDED = false;
            scancode_to_char(code, SHIFT)
        }
    }

    fn scancode_to_char(code: u8, shift: bool) -> Option<char> {
        match code {
            0x02 => Some(if shift { '!' } else { '1' }),
            0x03 => Some(if shift { '@' } else { '2' }),
            0x04 => Some(if shift { '#' } else { '3' }),
            0x05 => Some(if shift { '$' } else { '4' }),
            0x06 => Some(if shift { '%' } else { '5' }),
            0x07 => Some(if shift { '^' } else { '6' }),
            0x08 => Some(if shift { '&' } else { '7' }),
            0x09 => Some(if shift { '*' } else { '8' }),
            0x0A => Some(if shift { '(' } else { '9' }),
            0x0B => Some(if shift { ')' } else { '0' }),
            0x0C => Some(if shift { '_' } else { '-' }),
            0x0D => Some(if shift { '+' } else { '=' }),
            0x0E => Some('\x08'),
            0x10 => Some(if shift { 'Q' } else { 'q' }),
            0x11 => Some(if shift { 'W' } else { 'w' }),
            0x12 => Some(if shift { 'E' } else { 'e' }),
            0x13 => Some(if shift { 'R' } else { 'r' }),
            0x14 => Some(if shift { 'T' } else { 't' }),
            0x15 => Some(if shift { 'Y' } else { 'y' }),
            0x16 => Some(if shift { 'U' } else { 'u' }),
            0x17 => Some(if shift { 'I' } else { 'i' }),
            0x18 => Some(if shift { 'O' } else { 'o' }),
            0x19 => Some(if shift { 'P' } else { 'p' }),
            0x1A => Some(if shift { '{' } else { '[' }),
            0x1B => Some(if shift { '}' } else { ']' }),
            0x1C => Some('\n'),
            0x1E => Some(if shift { 'A' } else { 'a' }),
            0x1F => Some(if shift { 'S' } else { 's' }),
            0x20 => Some(if shift { 'D' } else { 'd' }),
            0x21 => Some(if shift { 'F' } else { 'f' }),
            0x22 => Some(if shift { 'G' } else { 'g' }),
            0x23 => Some(if shift { 'H' } else { 'h' }),
            0x24 => Some(if shift { 'J' } else { 'j' }),
            0x25 => Some(if shift { 'K' } else { 'k' }),
            0x26 => Some(if shift { 'L' } else { 'l' }),
            0x27 => Some(if shift { ':' } else { ';' }),
            0x28 => Some(if shift { '"' } else { '\'' }),
            0x29 => Some(if shift { '~' } else { '`' }),
            0x2B => Some(if shift { '|' } else { '\\' }),
            0x2C => Some(if shift { 'Z' } else { 'z' }),
            0x2D => Some(if shift { 'X' } else { 'x' }),
            0x2E => Some(if shift { 'C' } else { 'c' }),
            0x2F => Some(if shift { 'V' } else { 'v' }),
            0x30 => Some(if shift { 'B' } else { 'b' }),
            0x31 => Some(if shift { 'N' } else { 'n' }),
            0x32 => Some(if shift { 'M' } else { 'm' }),
            0x33 => Some(if shift { '<' } else { ',' }),
            0x34 => Some(if shift { '>' } else { '.' }),
            0x35 => Some(if shift { '?' } else { '/' }),
            0x39 => Some(' '),
            // Page keys only
            0x49 => Some('\x12'), // Page Up
            0x51 => Some('\x13'), // Page Down
            _ => None,
        }
    }

    unsafe fn inb(port: u16) -> u8 {
        let value: u8;
        core::arch::asm!("in al, dx", out("al") value, in("dx") port);
        value
    }
}

// INPUT HANDLING

mod input {
    use super::*;
    use alloc::string::String;

    static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
    static mut INPUT_BUFFER: [u8; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
    static mut INPUT_HEAD: usize = 0;
    static mut INPUT_TAIL: usize = 0;

    pub(super) fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
        state::write(prompt);
        read_into(buffer)
    }

    #[allow(dead_code)]
    pub(super) fn read_line_owned(prompt: &str) -> String {
        state::write(prompt);
        let mut buf = String::new();
        loop {
            let byte = read_input_char_blocking();
            match byte {
                b'\n' => {
                    state::write_byte(b'\n');
                    break;
                }
                b'\x08' | 0x7F => {
                    if buf.pop().is_some() {
                        state::write_byte(b'\x08');
                    }
                }
                byte if byte.is_ascii() && !byte.is_ascii_control() => {
                    buf.push(byte as char);
                    state::write_byte(byte);
                }
                _ => {}
            }
        }
        buf
    }

    pub fn push_input_char(byte: u8) {
        let normalized = normalize_byte(byte);

        // Handle special scroll keys (page scroll only)
        match normalized {
            0x12 => {
                // Page Up - scroll page up
                if let Some(console) = super::service::service_handle() {
                    let message = crate::kernel_core::ipc::ServiceMessage::new(12);
                    let _ = console.call(message); // ScrollPageUp opcode
                }
                return;
            }
            0x13 => {
                // Page Down - scroll page down
                if let Some(console) = super::service::service_handle() {
                    let message = crate::kernel_core::ipc::ServiceMessage::new(13);
                    let _ = console.call(message); // ScrollPageDown opcode
                }
                return;
            }
            _ => {}
        }

        input_enqueue(normalized);
    }

    fn read_input_char_blocking() -> u8 {
        loop {
            if let Some(byte) = input_dequeue() {
                return byte;
            }
            // Use HLT instruction for better power efficiency and compatibility
            x86_64::instructions::hlt();
        }
    }

    fn read_into(buffer: &mut [u8]) -> usize {
        let mut len = 0usize;
        loop {
            let byte = read_input_char_blocking();
            match byte {
                b'\n' => {
                    state::write_byte(b'\n');
                    break;
                }
                b'\x03' => {
                    // ETX (Ctrl+C)
                    // Special handling for Ctrl+C - clear buffer and return
                    buffer[0] = byte;
                    len = 1;
                    state::write_byte(b'^');
                    state::write_byte(b'C');
                    state::write_byte(b'\n');
                    break;
                }
                b'\x08' | 0x7F => {
                    if len > 0 {
                        len -= 1;
                        state::write_byte(b'\x08');
                    }
                }
                byte if byte.is_ascii() && !byte.is_ascii_control() => {
                    if len < buffer.len() {
                        buffer[len] = byte;
                        len += 1;
                        state::write_byte(byte);
                    }
                }
                _ => {}
            }
        }
        len
    }

    const fn normalize_byte(byte: u8) -> u8 {
        match byte {
            b'\r' => b'\n',
            _ => byte,
        }
    }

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
}

// CONSOLE STATE MANAGEMENT

mod state {
    use super::*;

    pub(super) fn clear() {
        with_console(|c| c.clear());
    }

    pub(super) fn clear_row(row: usize) {
        with_console(|c| c.clear_row(row));
    }

    pub(super) fn set_position(row: usize, col: usize) {
        with_console(|c| c.set_position(row, col));
    }

    pub(super) fn write(s: &str) {
        with_console(|c| c.write_str(s));
    }

    pub(super) fn write_line(s: &str) {
        with_console(|c| {
            c.write_str(s);
            c.newline();
        });
    }

    pub(super) fn writeline(s: &str) {
        with_console(|c| {
            if c.col != 0 {
                c.newline();
            }
            c.write_str(s);
            c.newline();
        });
    }

    pub(super) fn write_str_at(row: usize, col: usize, s: &str) {
        with_console(|c| c.write_str_at(row, col, s));
    }

    pub(super) fn write_char_at(row: usize, col: usize, ch: char) {
        with_console(|c| c.write_char_at(row, col, ch));
    }

    pub(super) fn blink() {
        with_console(|c| c.blink());
    }

    pub(super) fn write_byte(byte: u8) {
        with_console(|c| c.write_byte(byte));
    }

    pub(super) fn scroll_up_page() {
        with_console(|c| c.scroll_up_page());
    }

    pub(super) fn scroll_down_page() {
        with_console(|c| c.scroll_down_page());
    }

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

    static LOCK: AtomicBool = AtomicBool::new(false);
    static mut CONSOLE: Console = Console::new();

    struct Console {
        row: usize,
        col: usize,
        color: u8,
        current_line: [u8; WIDTH],
        scrollback: [[u8; WIDTH]; SCROLLBACK_LINES],
        scroll_head: usize,
        scroll_count: usize,
        scroll_position: usize, // برای track کردن scroll position
        esc_active: bool,
        esc_buf: [u8; ESC_BUF_LEN],
        esc_len: usize,
        command_history: [[u8; WIDTH]; 50], // command history buffer
        command_count: usize,
        command_head: usize,
        current_command_idx: usize,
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
                scroll_position: 0,
                esc_active: false,
                esc_buf: [0; ESC_BUF_LEN],
                esc_len: 0,
                command_history: [[b' '; WIDTH]; 50],
                command_count: 0,
                command_head: 0,
                current_command_idx: 0,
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

        fn scroll_up_page(&mut self) {
            // Page scroll up - increment scroll position but don't exceed available lines
            if self.scroll_count == 0 {
                return; // No scrollback content
            }

            let max_scroll = if self.scroll_count > HEIGHT {
                self.scroll_count - HEIGHT
            } else {
                0
            };

            if self.scroll_position < max_scroll {
                self.scroll_position += HEIGHT;
                if self.scroll_position > max_scroll {
                    self.scroll_position = max_scroll;
                }
                self.redraw_from_scrollback();
            }
        }

        fn scroll_down_page(&mut self) {
            // Page scroll down - decrement scroll position
            if self.scroll_position >= HEIGHT {
                self.scroll_position -= HEIGHT;
            } else {
                self.scroll_position = 0;
            }
            self.redraw_from_scrollback();
        }

        fn redraw_from_scrollback(&mut self) {
            if self.scroll_position == 0 {
                // بازگشت به حالت عادی - نمایش آخرین خطوط
                self.clear();
                self.row = 0;
                self.col = 0;
                return;
            }

            // Show content from scrollback buffer
            if self.scroll_count == 0 {
                return;
            }

            // Clear only the visible area and redraw from scrollback
            for row in 0..HEIGHT {
                self.clear_row(row);
            }

            // Calculate how many lines we can show
            let lines_to_show = HEIGHT.min(self.scroll_position).min(self.scroll_count);
            if lines_to_show == 0 {
                return;
            }

            // Simple approach: show the last 'lines_to_show' lines from scrollback
            self.row = 0;

            // Starting from the oldest line we want to show
            let start_idx = self.scroll_count - lines_to_show;

            for i in 0..lines_to_show {
                let line_idx = start_idx + i;
                if line_idx >= self.scroll_count {
                    break;
                }

                // Convert to circular buffer index
                let actual_idx = if self.scroll_count < SCROLLBACK_LINES {
                    line_idx
                } else {
                    (self.scroll_head + line_idx) % SCROLLBACK_LINES
                };

                for col in 0..WIDTH {
                    self.write_cell(self.row, col, self.scrollback[actual_idx][col]);
                }
                self.row += 1;
            }
            self.col = 0;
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
}

// CONSOLE SERVICE

mod service {
    use super::*;
    use crate::kernel_core::ipc::{
        self, ServiceDescriptor, ServiceError, ServiceHandle, ServiceId, ServiceMessage,
        ServiceResponse, ServiceResult,
    };

    const SERVICE_NAME: &str = "console";

    #[repr(u16)]
    pub(super) enum ConsoleOpcode {
        Clear = 1,
        ClearRow,
        SetPosition,
        Write,
        WriteLine,
        Writeline,
        Blink,
        ReadLine,
        WriteAt,
        WriteCharAt,
        ScrollPageUp,
        ScrollPageDown,
    }

    impl ConsoleOpcode {
        pub(super) const fn as_u16(self) -> u16 {
            self as u16
        }

        fn from_u16(raw: u16) -> Option<Self> {
            match raw {
                x if x == Self::Clear as u16 => Some(Self::Clear),
                x if x == Self::ClearRow as u16 => Some(Self::ClearRow),
                x if x == Self::SetPosition as u16 => Some(Self::SetPosition),
                x if x == Self::Write as u16 => Some(Self::Write),
                x if x == Self::WriteLine as u16 => Some(Self::WriteLine),
                x if x == Self::Writeline as u16 => Some(Self::Writeline),
                x if x == Self::Blink as u16 => Some(Self::Blink),
                x if x == Self::ReadLine as u16 => Some(Self::ReadLine),
                x if x == Self::WriteAt as u16 => Some(Self::WriteAt),
                x if x == Self::WriteCharAt as u16 => Some(Self::WriteCharAt),
                x if x == Self::ScrollPageUp as u16 => Some(Self::ScrollPageUp),
                x if x == Self::ScrollPageDown as u16 => Some(Self::ScrollPageDown),
                _ => None,
            }
        }
    }

    static SERVICE_ID: AtomicU16 = AtomicU16::new(0);

    pub fn init() -> ServiceResult<()> {
        let descriptor = ServiceDescriptor {
            name: SERVICE_NAME,
            handler: handle_console_message,
        };
        let handle = ipc::register_service(descriptor)?;
        let id = handle.id().raw();
        SERVICE_ID.store(id, Ordering::Release);
        Ok(())
    }

    pub(super) fn service_handle() -> Option<ServiceHandle> {
        let id = SERVICE_ID.load(Ordering::Acquire);
        if id != 0 {
            return Some(ServiceHandle::new(ServiceId::new(id)));
        }
        let handle = ipc::find_service(SERVICE_NAME)?;
        SERVICE_ID.store(handle.id().raw(), Ordering::Release);
        Some(handle)
    }

    fn handle_console_message(message: ServiceMessage<'_>) -> ServiceResult<ServiceResponse<'_>> {
        let opcode = ConsoleOpcode::from_u16(message.opcode).ok_or(ServiceError::InvalidPayload)?;
        match opcode {
            ConsoleOpcode::Clear => {
                state::clear();
                Ok(ServiceResponse::None)
            }
            ConsoleOpcode::ClearRow => {
                state::clear_row(message.value);
                Ok(ServiceResponse::None)
            }
            ConsoleOpcode::SetPosition => {
                state::set_position(message.value, message.aux);
                Ok(ServiceResponse::None)
            }
            ConsoleOpcode::Write => {
                if let Some(text) = message.str0 {
                    state::write(text);
                    Ok(ServiceResponse::None)
                } else {
                    Err(ServiceError::InvalidPayload)
                }
            }
            ConsoleOpcode::WriteLine => {
                if let Some(text) = message.str0 {
                    state::write_line(text);
                    Ok(ServiceResponse::None)
                } else {
                    Err(ServiceError::InvalidPayload)
                }
            }
            ConsoleOpcode::Writeline => {
                if let Some(text) = message.str0 {
                    state::writeline(text);
                    Ok(ServiceResponse::None)
                } else {
                    Err(ServiceError::InvalidPayload)
                }
            }
            ConsoleOpcode::Blink => {
                state::blink();
                Ok(ServiceResponse::None)
            }
            ConsoleOpcode::ReadLine => {
                let prompt = message.str0.ok_or(ServiceError::InvalidPayload)?;
                let buffer = message.buffer.ok_or(ServiceError::InvalidPayload)?;
                let len = input::read_line(prompt, buffer);
                Ok(ServiceResponse::Usize(len))
            }
            ConsoleOpcode::WriteAt => {
                if let Some(text) = message.str0 {
                    state::write_str_at(message.value, message.aux, text);
                    Ok(ServiceResponse::None)
                } else {
                    Err(ServiceError::InvalidPayload)
                }
            }
            ConsoleOpcode::WriteCharAt => {
                if let Some(bytes) = message.bytes {
                    if let Some(&byte) = bytes.first() {
                        state::write_char_at(message.value, message.aux, byte as char);
                        return Ok(ServiceResponse::None);
                    }
                }
                Err(ServiceError::InvalidPayload)
            }
            ConsoleOpcode::ScrollPageUp => {
                state::scroll_up_page();
                Ok(ServiceResponse::None)
            }
            ConsoleOpcode::ScrollPageDown => {
                state::scroll_down_page();
                Ok(ServiceResponse::None)
            }
        }
    }
}

// CONSOLE CLIENT

mod client {
    use super::*;
    use crate::kernel_core::ipc::{
        ServiceError, ServiceHandle, ServiceMessage, ServiceResponse, ServiceResult,
    };

    #[derive(Clone, Copy)]
    pub struct ConsoleClient {
        handle: ServiceHandle,
    }

    impl ConsoleClient {
        pub fn connect() -> ServiceResult<Self> {
            let handle = super::service::service_handle().ok_or(ServiceError::NotFound)?;
            Ok(Self { handle })
        }

        pub fn clear(&self) {
            let _ = self.handle.call(ServiceMessage::new(
                super::service::ConsoleOpcode::Clear.as_u16(),
            ));
        }

        pub fn blink(&self) {
            let _ = self.handle.call(ServiceMessage::new(
                super::service::ConsoleOpcode::Blink.as_u16(),
            ));
        }

        pub fn write(&self, text: &str) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::Write.as_u16()).with_str(text),
            );
        }

        pub fn write_line(&self, text: &str) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::WriteLine.as_u16())
                    .with_str(text),
            );
        }

        pub fn writeline(&self, text: &str) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::Writeline.as_u16())
                    .with_str(text),
            );
        }

        pub fn clear_row(&self, row: usize) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::ClearRow.as_u16())
                    .with_value(row),
            );
        }

        pub fn set_position(&self, row: usize, col: usize) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::SetPosition.as_u16())
                    .with_value(row)
                    .with_aux(col),
            );
        }

        pub fn write_str_at(&self, row: usize, col: usize, text: &str) {
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::WriteAt.as_u16())
                    .with_value(row)
                    .with_aux(col)
                    .with_str(text),
            );
        }

        pub fn write_char_at(&self, row: usize, col: usize, ch: char) {
            let byte = [ch as u8];
            let _ = self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::WriteCharAt.as_u16())
                    .with_value(row)
                    .with_aux(col)
                    .with_bytes(&byte),
            );
        }

        pub fn read_line(&self, prompt: &str, buffer: &mut [u8]) -> usize {
            match self.handle.call(
                ServiceMessage::new(super::service::ConsoleOpcode::ReadLine.as_u16())
                    .with_str(prompt)
                    .with_buffer(buffer),
            ) {
                Ok(ServiceResponse::Usize(len)) => len,
                _ => 0,
            }
        }
    }
}

// PUBLIC INTERFACE

pub use client::ConsoleClient;
pub use input::push_input_char;

// Public function to get a console client
pub fn client() -> Option<ConsoleClient> {
    ConsoleClient::connect().ok()
}
