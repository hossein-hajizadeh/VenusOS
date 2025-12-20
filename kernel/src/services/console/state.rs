use core::{
    arch::asm,
    hint::spin_loop,
    sync::atomic::{AtomicBool, Ordering},
};

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;

const SCROLLBACK_LINES: usize = 2000;
const ESC_BUF_LEN: usize = 16;

// PUBLIC API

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

pub fn invert_cell(row: usize, col: usize) {
    with_console(|c| c.invert_cell(row, col));
}

pub fn restore_cell(row: usize, col: usize) {
    with_console(|c| c.restore_cell(row, col));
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

// LOCKING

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

// CONSOLE

struct Console {
    row: usize,
    col: usize,
    color: u8,

    current_line: [u8; WIDTH],

    scrollback: [[u8; WIDTH]; SCROLLBACK_LINES],
    scroll_head: usize,
    scroll_count: usize,
    scroll_position: usize, // 0 = live mode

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
            scroll_position: 0,

            esc_active: false,
            esc_buf: [0; ESC_BUF_LEN],
            esc_len: 0,
        }
    }

    fn clear(&mut self) {
        for row in 0..HEIGHT {
            self.clear_row(row);
        }
        self.row = 0;
        self.col = 0;
        self.scroll_position = 0;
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
        for b in s.bytes() {
            self.write_byte(b);
        }
    }

    fn write_str_at(&mut self, row: usize, col: usize, s: &str) {
        for (i, b) in s.bytes().enumerate() {
            let c = col + i;
            if row < HEIGHT && c < WIDTH {
                self.write_cell(row, c, b);
            }
        }
    }

    fn write_char_at(&mut self, row: usize, col: usize, ch: char) {
        if row < HEIGHT && col < WIDTH && ch.is_ascii() {
            self.write_cell(row, col, ch as u8);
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
            b'\r' => self.col = 0,
            b'\x08' | 0x7F => self.backspace(),
            byte if byte.is_ascii() => {
                self.record_char(byte);
                self.write_cell(self.row, self.col, byte);
                self.advance();
            }
            _ => {}
        }
    }

    fn newline(&mut self) {
        self.commit_line();
        self.col = 0;
        self.row += 1;

        if self.row >= HEIGHT {
            self.row = HEIGHT - 1;
        }

        self.current_line = [b' '; WIDTH];
        self.scroll_position = 0;
        self.redraw_live();
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            self.col -= 1;
            self.write_cell(self.row, self.col, b' ');
            self.current_line[self.col] = b' ';
        }
    }

    fn advance(&mut self) {
        self.col += 1;
        if self.col >= WIDTH {
            self.newline();
        }
    }

    fn write_cell(&self, row: usize, col: usize, byte: u8) {
        let entry = ((self.color as u16) << 8) | byte as u16;
        unsafe {
            VGA_BUFFER.add(row * WIDTH + col).write_volatile(entry);
        }
    }

    fn blink(&mut self) {
        for _ in 0..5_000_000 {
            unsafe { asm!("nop") };
        }
    }

    fn invert_cell(&mut self, row: usize, col: usize) {
        if row >= HEIGHT || col >= WIDTH {
            return;
        }

        unsafe {
            let cell = VGA_BUFFER.add(row * WIDTH + col).read_volatile();
            let byte = (cell & 0x00FF) as u8;
            let attr = (cell >> 8) as u8;
            let blink = attr & 0x80;
            let fg = attr & 0x0F;
            let bg = (attr & 0x70) >> 4;
            let new_attr = blink | (fg << 4) | bg;
            let new_cell = ((new_attr as u16) << 8) | byte as u16;
            VGA_BUFFER.add(row * WIDTH + col).write_volatile(new_cell);
        }
    }

    fn restore_cell(&mut self, row: usize, col: usize) {
        if row >= HEIGHT || col >= WIDTH {
            return;
        }

        unsafe {
            let cell = VGA_BUFFER.add(row * WIDTH + col).read_volatile();
            let byte = (cell & 0x00FF) as u8;
            let new_cell = ((self.color as u16) << 8) | byte as u16;
            VGA_BUFFER.add(row * WIDTH + col).write_volatile(new_cell);
        }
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

    fn scroll_up_page(&mut self) {
        if self.scroll_count <= HEIGHT {
            return;
        }

        let max = self.scroll_count - HEIGHT;
        self.scroll_position = (self.scroll_position + HEIGHT).min(max);
        self.redraw_from_scrollback();
    }

    fn scroll_down_page(&mut self) {
        if self.scroll_position == 0 {
            return;
        }

        self.scroll_position = self.scroll_position.saturating_sub(HEIGHT);

        if self.scroll_position == 0 {
            self.redraw_live();
        } else {
            self.redraw_from_scrollback();
        }
    }

    fn redraw_live(&mut self) {
        for row in 0..HEIGHT {
            self.clear_row(row);
        }

        // تعداد خطوطی که از scrollback نمایش می‌دهیم
        let history_lines = self.scroll_count.min(HEIGHT - 1);
        let start = self.scroll_count - history_lines;

        let oldest = if self.scroll_count < SCROLLBACK_LINES {
            0
        } else {
            (self.scroll_head + SCROLLBACK_LINES - self.scroll_count) % SCROLLBACK_LINES
        };

        // رسم scrollback
        for i in 0..history_lines {
            let idx = (oldest + start + i) % SCROLLBACK_LINES;
            for col in 0..WIDTH {
                self.write_cell(i, col, self.scrollback[idx][col]);
            }
        }

        // ✅ رسم خط زنده در آخرین سطر
        let live_row = HEIGHT - 1;
        for col in 0..WIDTH {
            self.write_cell(live_row, col, self.current_line[col]);
        }

        self.row = live_row;
    }

    fn redraw_from_scrollback(&mut self) {
        for row in 0..HEIGHT {
            self.clear_row(row);
        }

        let end = self.scroll_count.saturating_sub(self.scroll_position);
        let start = end.saturating_sub(HEIGHT);
        let lines = end - start;

        let oldest = if self.scroll_count < SCROLLBACK_LINES {
            0
        } else {
            (self.scroll_head + SCROLLBACK_LINES - self.scroll_count) % SCROLLBACK_LINES
        };

        self.row = 0;
        for i in 0..lines {
            let idx = (oldest + start + i) % SCROLLBACK_LINES;
            for col in 0..WIDTH {
                self.write_cell(self.row, col, self.scrollback[idx][col]);
            }
            self.row += 1;
        }

        self.col = self
            .current_line
            .iter()
            .position(|&c| c == b' ')
            .unwrap_or(WIDTH);
    }

    fn process_escape(&mut self, byte: u8) -> bool {
        if self.esc_len < ESC_BUF_LEN {
            self.esc_buf[self.esc_len] = byte;
            self.esc_len += 1;
        }
        byte.is_ascii_alphabetic()
    }

    fn set_position(&mut self, row: usize, col: usize) {
        self.row = row.min(HEIGHT - 1);
        self.col = col.min(WIDTH - 1);
        // ❌ current_line دیگر پاک نمی‌شود
    }
}
