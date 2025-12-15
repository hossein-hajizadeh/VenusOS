use core::{
    arch::asm,
    hint::spin_loop,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;

const SCROLLBACK_LINES: usize = 2000;
const ESC_BUF_LEN: usize = 16;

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
        // Simple page scroll - just increment scroll position
        if self.scroll_position < self.scroll_count {
            self.scroll_position = self.scroll_position.saturating_add(HEIGHT);
            self.redraw_from_scrollback();
        }
    }

    fn scroll_down_page(&mut self) {
        // Simple page scroll - just decrement scroll position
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
        } else {
            // نمایش خطوط بر اساس scroll position
            self.clear();
            let lines_to_show = HEIGHT.min(self.scroll_position);
            let start_idx = self.scroll_count - self.scroll_position;

            self.row = 0;
            for i in 0..lines_to_show {
                let line_idx =
                    (self.scroll_head + SCROLLBACK_LINES - self.scroll_count + start_idx + i)
                        % SCROLLBACK_LINES;
                for col in 0..WIDTH {
                    self.write_cell(self.row, col, self.scrollback[line_idx][col]);
                }
                self.row += 1;
            }
            self.col = 0;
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
