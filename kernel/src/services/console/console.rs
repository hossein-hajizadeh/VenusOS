use core::{
    arch::asm,
    hint::spin_loop,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use crate::drivers::display::{framebuffer, vga_text};

const DEFAULT_WIDTH: usize = 80;
const DEFAULT_HEIGHT: usize = 25;
const MAX_WIDTH: usize = 240;
const MAX_HEIGHT: usize = 200;

const SCROLLBACK_LINES: usize = 2000;
const ESC_BUF_LEN: usize = 16;

static mut FRAMEBUFFER: Option<framebuffer::Framebuffer> = None;
static FB_ACTIVE: AtomicBool = AtomicBool::new(false);
static CONSOLE_WIDTH: AtomicUsize = AtomicUsize::new(DEFAULT_WIDTH);
static CONSOLE_HEIGHT: AtomicUsize = AtomicUsize::new(DEFAULT_HEIGHT);

pub(super) fn enable_framebuffer(init: framebuffer::FramebufferInit) {
    set_console_geometry(init.cols, init.rows);
    unsafe {
        FRAMEBUFFER = Some(init.fb);
    }
    FB_ACTIVE.store(true, Ordering::Release);
    vga_text::disable_hw_cursor();
    with_console(|c| {
        c.hide_cursor();
        c.redraw_live();
    });
}

#[allow(dead_code)] // not called yet
pub(super) fn disable_framebuffer() {
    FB_ACTIVE.store(false, Ordering::Release);
    unsafe {
        FRAMEBUFFER = None;
    }
    set_console_geometry(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    vga_text::disable_hw_cursor();
    with_console(|c| {
        c.hide_cursor();
        c.redraw_live();
    });
}

pub(super) fn init_vga() {
    vga_text::disable_hw_cursor();
}

fn framebuffer() -> Option<&'static framebuffer::Framebuffer> {
    unsafe { FRAMEBUFFER.as_ref() }
}

fn framebuffer_active() -> bool {
    FB_ACTIVE.load(Ordering::Acquire)
}

fn set_console_geometry(cols: usize, rows: usize) {
    let cols = cols.clamp(1, MAX_WIDTH);
    let rows = rows.clamp(1, MAX_HEIGHT);
    CONSOLE_WIDTH.store(cols, Ordering::Relaxed);
    CONSOLE_HEIGHT.store(rows, Ordering::Relaxed);
}

/// The text size of the screen: (columns, rows).
pub(super) fn size() -> (usize, usize) {
    (console_width(), console_height())
}

fn console_width() -> usize {
    CONSOLE_WIDTH.load(Ordering::Relaxed)
}

fn console_height() -> usize {
    CONSOLE_HEIGHT.load(Ordering::Relaxed)
}

// LOCKING

/// A short busy-wait pause. It does not touch the console, so it takes no lock.
pub(super) fn blink() {
    for _ in 0..5_000_000 {
        unsafe { asm!("nop") };
    }
}

/// Run `f` with the console locked.
///
/// The lock is also taken from interrupt handlers (the mouse draws its cursor). Interrupts stay
/// off while it is held: if an interrupt arrived while a thread holds the lock, its handler
/// would spin forever, because the thread cannot release the lock until the handler returns.
pub(super) fn with_console<F, R>(f: F) -> R
where
    F: FnOnce(&mut Console) -> R,
{
    x86_64::instructions::interrupts::without_interrupts(|| {
        while LOCK
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }

        let res = f(unsafe { &mut CONSOLE });
        LOCK.store(false, Ordering::Release);
        res
    })
}

static LOCK: AtomicBool = AtomicBool::new(false);
static mut CONSOLE: Console = Console::new();

// CONSOLE

pub(super) struct Console {
    row: usize,
    col: usize,
    color: u8,
    cursor_visible: bool,

    current_line: [u8; MAX_WIDTH],
    // What is currently drawn in each cell, so the cursor can be inverted and restored.
    screen: [[u8; MAX_WIDTH]; MAX_HEIGHT],

    scrollback: [[u8; MAX_WIDTH]; SCROLLBACK_LINES],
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
            cursor_visible: false,

            current_line: [b' '; MAX_WIDTH],
            screen: [[b' '; MAX_WIDTH]; MAX_HEIGHT],

            scrollback: [[b' '; MAX_WIDTH]; SCROLLBACK_LINES],
            scroll_head: 0,
            scroll_count: 0,
            scroll_position: 0,

            esc_active: false,
            esc_buf: [0; ESC_BUF_LEN],
            esc_len: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        for row in 0..console_height() {
            self.clear_row(row);
        }
        self.row = 0;
        self.col = 0;
        self.scroll_position = 0;
    }

    pub(super) fn clear_row(&mut self, row: usize) {
        let width = console_width();
        if row >= console_height() {
            return;
        }
        for col in 0..width {
            self.write_cell(row, col, b' ');
        }
    }

    pub(super) fn col(&self) -> usize {
        self.col
    }

    pub(super) fn show_cursor(&mut self) {
        if self.cursor_visible {
            return;
        }
        self.invert_cell(self.row, self.col);
        self.cursor_visible = true;
    }

    pub(super) fn hide_cursor(&mut self) {
        if !self.cursor_visible {
            return;
        }
        self.restore_cell(self.row, self.col);
        self.cursor_visible = false;
    }

    pub(super) fn write_str(&mut self, s: &str) {
        for b in s.bytes() {
            self.write_byte(b);
        }
    }

    pub(super) fn write_str_at(&mut self, row: usize, col: usize, s: &str) {
        let width = console_width();
        let height = console_height();
        for (i, b) in s.bytes().enumerate() {
            let c = col + i;
            if row < height && c < width {
                self.write_cell(row, c, b);
            }
        }
    }

    pub(super) fn write_char_at(&mut self, row: usize, col: usize, ch: char) {
        if row < console_height() && col < console_width() && ch.is_ascii() {
            self.write_cell(row, col, ch as u8);
        }
    }

    pub(super) fn write_byte(&mut self, byte: u8) {
        if self.esc_active {
            if self.process_escape(byte) {
                self.apply_escape();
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
            // A tab moves to the next column that is a multiple of 8.
            b'\t' => loop {
                self.record_char(b' ');
                self.write_cell(self.row, self.col, b' ');
                self.advance();
                if self.col % 8 == 0 {
                    break;
                }
            },
            byte if byte.is_ascii() => {
                self.record_char(byte);
                self.write_cell(self.row, self.col, byte);
                self.advance();
            }
            _ => {}
        }
    }

    pub(super) fn newline(&mut self) {
        let fb_active = framebuffer_active();
        let was_scrolled = self.scroll_position != 0;
        self.commit_line();
        self.col = 0;
        self.row += 1;

        let height = console_height();
        if self.row >= height {
            if fb_active {
                if let Some(fb) = framebuffer() {
                    framebuffer::scroll_up(fb, console_height());
                }
                self.screen.copy_within(1..height, 0);
                self.screen[height - 1] = [b' '; MAX_WIDTH];
                self.row = height - 1;
            } else {
                self.row = height - 1;
            }
        }

        self.current_line = [b' '; MAX_WIDTH];
        self.scroll_position = 0;
        if fb_active {
            if was_scrolled {
                self.redraw_live();
            } else {
                self.clear_row(self.row);
            }
            return;
        }
        self.redraw_live();
    }

    pub(super) fn backspace(&mut self) {
        if self.col > 0 {
            self.col -= 1;
            self.write_cell(self.row, self.col, b' ');
            self.current_line[self.col] = b' ';
        }
    }

    /// Move the cursor one cell left without changing the text, to the end of the previous row
    /// at the start of a row.
    pub(super) fn cursor_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = console_width() - 1;
        }
    }

    /// Move the cursor one cell right without changing the text.
    pub(super) fn cursor_right(&mut self) {
        self.col += 1;
        if self.col >= console_width() {
            self.col = 0;
            self.row = (self.row + 1).min(console_height() - 1);
        }
    }

    pub(super) fn advance(&mut self) {
        self.col += 1;
        if self.col >= console_width() {
            self.newline();
        }
    }

    pub(super) fn write_cell(&mut self, row: usize, col: usize, byte: u8) {
        if row >= console_height() || col >= console_width() {
            return;
        }
        self.screen[row][col] = byte;
        if let Some(fb) = framebuffer() {
            framebuffer::draw_cell(fb, row, col, byte, false);
        } else {
            vga_text::write_cell(row, col, byte, self.color);
        }
    }

    pub(super) fn cell_byte(&self, row: usize, col: usize) -> u8 {
        if row >= console_height() || col >= console_width() {
            return b' ';
        }
        self.screen[row][col]
    }

    pub(super) fn invert_cell(&mut self, row: usize, col: usize) {
        if row >= console_height() || col >= console_width() {
            return;
        }

        if let Some(fb) = framebuffer() {
            framebuffer::draw_cell(fb, row, col, self.cell_byte(row, col), true);
        } else {
            vga_text::invert_cell(row, col);
        }
    }

    pub(super) fn restore_cell(&mut self, row: usize, col: usize) {
        if row >= console_height() || col >= console_width() {
            return;
        }

        if let Some(fb) = framebuffer() {
            framebuffer::draw_cell(fb, row, col, self.cell_byte(row, col), false);
        } else {
            vga_text::restore_cell(row, col, self.color);
        }
    }

    pub(super) fn record_char(&mut self, byte: u8) {
        if self.col < console_width() {
            self.current_line[self.col] = byte;
        }
    }

    pub(super) fn commit_line(&mut self) {
        self.scrollback[self.scroll_head] = self.current_line;
        self.scroll_head = (self.scroll_head + 1) % SCROLLBACK_LINES;
        if self.scroll_count < SCROLLBACK_LINES {
            self.scroll_count += 1;
        }
    }

    pub(super) fn scroll_up_page(&mut self) {
        let height = console_height();
        if self.scroll_count <= height {
            return;
        }

        let max = self.scroll_count - height;
        self.scroll_position = (self.scroll_position + height).min(max);
        self.redraw_from_scrollback();
    }

    pub(super) fn scroll_down_page(&mut self) {
        if self.scroll_position == 0 {
            return;
        }

        self.scroll_position = self.scroll_position.saturating_sub(console_height());

        if self.scroll_position == 0 {
            self.redraw_live();
        } else {
            self.redraw_from_scrollback();
        }
    }

    pub(super) fn redraw_live(&mut self) {
        let width = console_width();
        let height = console_height();
        for row in 0..height {
            self.clear_row(row);
        }

        let history_lines = self.scroll_count.min(height.saturating_sub(1));
        let start = self.scroll_count - history_lines;

        let oldest = if self.scroll_count < SCROLLBACK_LINES {
            0
        } else {
            (self.scroll_head + SCROLLBACK_LINES - self.scroll_count) % SCROLLBACK_LINES
        };

        for i in 0..history_lines {
            let idx = (oldest + start + i) % SCROLLBACK_LINES;
            for col in 0..width {
                self.write_cell(i, col, self.scrollback[idx][col]);
            }
        }

        let live_row = height - 1;
        for col in 0..width {
            self.write_cell(live_row, col, self.current_line[col]);
        }

        self.row = live_row;
    }

    pub(super) fn redraw_from_scrollback(&mut self) {
        let width = console_width();
        let height = console_height();
        for row in 0..height {
            self.clear_row(row);
        }

        let end = self.scroll_count.saturating_sub(self.scroll_position);
        let start = end.saturating_sub(height);
        let lines = end - start;

        let oldest = if self.scroll_count < SCROLLBACK_LINES {
            0
        } else {
            (self.scroll_head + SCROLLBACK_LINES - self.scroll_count) % SCROLLBACK_LINES
        };

        self.row = 0;
        for i in 0..lines {
            let idx = (oldest + start + i) % SCROLLBACK_LINES;
            for col in 0..width {
                self.write_cell(self.row, col, self.scrollback[idx][col]);
            }
            self.row += 1;
        }

        self.col = self
            .current_line
            .iter()
            .position(|&c| c == b' ')
            .unwrap_or(width);
    }

    pub(super) fn process_escape(&mut self, byte: u8) -> bool {
        if self.esc_len < ESC_BUF_LEN {
            self.esc_buf[self.esc_len] = byte;
            self.esc_len += 1;
        }
        byte.is_ascii_alphabetic()
    }

    /// Act on a finished escape sequence (in `esc_buf`, without the ESC). Only the few that a
    /// full-screen program such as a game or an editor needs, from the ANSI/VT100 set that Linux
    /// terminals understand. `ESC [` starts each one, the numbers in the middle are its
    /// parameters, and the letter at the end says what to do:
    ///
    /// | sequence        | does                                                   |
    /// |-----------------|--------------------------------------------------------|
    /// | `ESC[row;colH`  | put the cursor at row, column (counted from 1)         |
    /// | `ESC[nA` ... `D`| move it n cells up, down, right, left                  |
    /// | `ESC[J`, `2J`   | clear from the cursor to the end of the screen, or all |
    /// | `ESC[K`, `2K`   | clear from the cursor to the end of the line, or all   |
    ///
    /// Everything else (colours `m`, hiding the cursor `?25l`, ...) is ignored.
    fn apply_escape(&mut self) {
        let len = self.esc_len.min(ESC_BUF_LEN);
        let Some((&action, body)) = self.esc_buf[..len].split_last() else {
            return;
        };
        let Some(params) = body.strip_prefix(b"[") else {
            return;
        };
        if params.first() == Some(&b'?') {
            return;
        }
        // Up to two numbers; a missing one is 0.
        let mut numbers = [0usize; 2];
        for (i, part) in params.split(|&b| b == b';').take(2).enumerate() {
            for &digit in part.iter().filter(|b| b.is_ascii_digit()) {
                numbers[i] = (numbers[i] * 10 + (digit - b'0') as usize).min(1000);
            }
        }
        let count = numbers[0].max(1);
        let (width, height) = (console_width(), console_height());
        match action {
            b'H' | b'f' => self.move_to(numbers[0].max(1) - 1, numbers[1].max(1) - 1),
            b'A' => self.move_to(self.row.saturating_sub(count), self.col),
            b'B' => self.move_to(self.row + count, self.col),
            b'C' => self.move_to(self.row, self.col + count),
            b'D' => self.move_to(self.row, self.col.saturating_sub(count)),
            b'J' => {
                let (from, to) = match numbers[0] {
                    0 => (self.row * width + self.col, width * height),
                    1 => (0, self.row * width + self.col + 1),
                    _ => (0, width * height),
                };
                for cell in from..to {
                    self.blank_cell(cell / width, cell % width);
                }
            }
            b'K' => {
                let (from, to) = match numbers[0] {
                    0 => (self.col, width),
                    1 => (0, self.col + 1),
                    _ => (0, width),
                };
                for col in from..to {
                    self.blank_cell(self.row, col);
                }
            }
            _ => {}
        }
    }

    /// Move the cursor for an escape sequence. The line being written (`current_line`, which
    /// goes into the scrollback at the next newline) becomes the text of the new row.
    fn move_to(&mut self, row: usize, col: usize) {
        self.set_position(row, col);
        self.current_line = self.screen[self.row];
    }

    fn blank_cell(&mut self, row: usize, col: usize) {
        self.write_cell(row, col, b' ');
        if row == self.row && col < MAX_WIDTH {
            self.current_line[col] = b' ';
        }
    }

    pub(super) fn set_position(&mut self, row: usize, col: usize) {
        let height = console_height();
        let width = console_width();
        self.row = row.min(height - 1);
        self.col = col.min(width - 1);
    }
}
