use alloc::string::String;
use core::hint::spin_loop;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::services::console::state;

/// What the input queue holds: a typed byte (0-255: characters, and the control codes of
/// Ctrl+letter, Esc, Enter, Tab, Backspace), or one of these keys that type nothing.
/// A program in raw mode gets them as the escape sequences a Linux terminal sends (see
/// `kernel_core::syscall::linux::terminal`).
pub mod key {
    pub const UP: u16 = 0x100;
    pub const DOWN: u16 = 0x101;
    pub const LEFT: u16 = 0x102;
    pub const RIGHT: u16 = 0x103;
    pub const HOME: u16 = 0x104;
    pub const END: u16 = 0x105;
    pub const INSERT: u16 = 0x106;
    pub const DELETE: u16 = 0x107;
    pub const PAGE_UP: u16 = 0x108;
    pub const PAGE_DOWN: u16 = 0x109;
    /// F1 to F12 are `F1` to `F1 + 11`.
    pub const F1: u16 = 0x110;
}

/// Ctrl+letter, as the keyboard sends it.
const fn ctrl(letter: u8) -> u16 {
    (letter - b'a' + 1) as u16
}

const CTRL_A: u16 = ctrl(b'a');
const CTRL_C: u16 = ctrl(b'c');
const CTRL_D: u16 = ctrl(b'd');
const CTRL_E: u16 = ctrl(b'e');
const CTRL_K: u16 = ctrl(b'k');
const CTRL_L: u16 = ctrl(b'l');
const CTRL_U: u16 = ctrl(b'u');
const CTRL_W: u16 = ctrl(b'w');
const ESC: u16 = 0x1B;
const BACKSPACE: u16 = 0x08;
const DEL: u16 = 0x7F;
const ENTER: u16 = b'\n' as u16;
const TAB: u16 = b'\t' as u16;

/// What a line read returns, as a one-byte "line", when it ends without Enter.
pub const LINE_INTERRUPTED: u8 = 0x03;
pub const LINE_END_OF_INPUT: u8 = 0x04;

const INPUT_QUEUE_SIZE: usize = 256;

static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
static mut INPUT_BUFFER: [u16; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
static mut INPUT_HEAD: usize = 0;
static mut INPUT_TAIL: usize = 0;

// PUBLIC API

/// A byte that arrived on the serial port: it goes in as typed.
pub fn push_input_char(byte: u8) {
    input_enqueue(byte as u16);
}

/// A key from the keyboard: a byte, or one of the codes in [`key`].
pub fn push_input_key(key: u16) {
    input_enqueue(key);
}

/// Scroll the screen back (`up`) or forward one page.
pub fn scroll_page(up: bool) {
    if up {
        state::scroll_up_page();
    } else {
        state::scroll_down_page();
    }
}

pub fn push_history(command: &str) {
    history::push(command);
}

/// The shell's earlier commands, oldest first.
pub fn history_entries() -> alloc::vec::Vec<String> {
    history::all()
}

pub fn clear_history() {
    history::clear();
}

pub type CompletionHandler = fn(&str) -> Option<String>;

pub fn register_completion(handler: CompletionHandler) {
    completion::register(handler);
}

#[allow(dead_code)] // not called yet
pub fn clear_completion() {
    completion::clear();
}

/// Show `prompt` and read a line for the shell: with history (Up/Down), tab completion and
/// Ctrl+L to clear the screen. See [`read_line_plain`] for the rest.
pub fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
    state::write(prompt);
    read_into(prompt, buffer, true)
}

/// Read one line for a user program: echo and line editing work, but there is no shell
/// history or tab completion. Returns the number of bytes stored (without the newline).
///
/// Ctrl+C gives the one-byte line [`LINE_INTERRUPTED`], and Ctrl+D on an empty line gives
/// [`LINE_END_OF_INPUT`]; nothing typed can be those bytes.
pub fn read_line_plain(buffer: &mut [u8]) -> usize {
    read_into("", buffer, false)
}

/// The next key typed, if one is waiting: no waiting, no echo, no line editing. For a program
/// that reads single keys (a terminal in raw mode): a byte, or one of the codes in [`key`].
pub fn read_key() -> Option<u16> {
    input_dequeue()
}

/// True if a key was typed and not read yet. Nothing is taken from the queue.
pub fn has_input() -> bool {
    let mut waiting = false;
    with_input_queue(|head, tail, _| waiting = *head != *tail);
    waiting
}

/// Throw away the keys typed but not read yet.
pub fn discard_input() {
    while input_dequeue().is_some() {}
}

// INTERNAL

/// The line being typed, and where the cursor is in it.
struct Line<'a> {
    buffer: &'a mut [u8],
    len: usize,
    pos: usize,
}

impl Line<'_> {
    /// Remove `count` characters before the cursor.
    fn erase_before(&mut self, count: usize) {
        let count = count.min(self.pos);
        if count == 0 {
            return;
        }
        self.buffer
            .copy_within(self.pos..self.len, self.pos - count);
        self.len -= count;
        self.pos -= count;
        move_left(count);
        redraw_tail(self.buffer, self.pos, self.len, count);
    }

    /// Remove `count` characters from the cursor on.
    fn erase_after(&mut self, count: usize) {
        let count = count.min(self.len - self.pos);
        if count == 0 {
            return;
        }
        self.buffer
            .copy_within(self.pos + count..self.len, self.pos);
        self.len -= count;
        redraw_tail(self.buffer, self.pos, self.len, count);
    }

    /// How many characters Ctrl+W removes: the spaces before the cursor, then the word.
    fn word_before(&self) -> usize {
        let text = &self.buffer[..self.pos];
        let spaces = text.iter().rev().take_while(|b| **b == b' ').count();
        let word = text[..self.pos - spaces]
            .iter()
            .rev()
            .take_while(|b| **b != b' ')
            .count();
        spaces + word
    }

    fn move_to(&mut self, pos: usize) {
        if pos < self.pos {
            move_left(self.pos - pos);
        } else {
            move_right(pos - self.pos);
        }
        self.pos = pos;
    }
}

/// Read a line with simple editing:
///
/// | key                    | does                                         |
/// |------------------------|----------------------------------------------|
/// | Left, Right            | move the cursor                              |
/// | Home / Ctrl+A, End / Ctrl+E | go to the start or the end              |
/// | Backspace, Delete      | remove the character before or under it      |
/// | Ctrl+U, Esc            | remove the whole line                        |
/// | Ctrl+K                 | remove from the cursor to the end            |
/// | Ctrl+W                 | remove the word before the cursor            |
/// | Ctrl+D                 | on an empty line: the end of the input       |
/// | PgUp, PgDn             | scroll the screen                            |
/// | Up, Down, Tab, Ctrl+L  | (shell only) history, completion, clear      |
fn read_into(prompt: &str, buffer: &mut [u8], interactive: bool) -> usize {
    // On the serial port only: the shell or a program now waits for a line. A test that types
    // into VenusOS waits for this instead of for a fixed time.
    let _ = core::fmt::Write::write_str(
        &mut crate::drivers::serial::logger(),
        "[INPUT] waiting for a line\n",
    );
    let mut line = Line {
        buffer,
        len: 0,
        pos: 0,
    };
    let mut history_cursor: Option<usize> = None;

    loop {
        state::show_cursor();
        let key = read_key_blocking();
        state::hide_cursor();
        match key {
            ENTER => {
                move_right(line.len - line.pos);
                state::write_byte(b'\n');
                break;
            }
            CTRL_C => {
                move_right(line.len - line.pos);
                line.buffer[0] = LINE_INTERRUPTED;
                state::write("^C\n");
                return 1;
            }
            CTRL_D if line.len == 0 && !interactive => {
                line.buffer[0] = LINE_END_OF_INPUT;
                return 1;
            }
            CTRL_D | key::DELETE => line.erase_after(1),
            BACKSPACE | DEL => line.erase_before(1),
            CTRL_W => line.erase_before(line.word_before()),
            CTRL_K => line.erase_after(line.len - line.pos),
            CTRL_U | ESC => {
                line.move_to(line.len);
                line.erase_before(line.len);
            }
            key::LEFT if line.pos > 0 => line.move_to(line.pos - 1),
            key::RIGHT if line.pos < line.len => line.move_to(line.pos + 1),
            key::HOME | CTRL_A => line.move_to(0),
            key::END | CTRL_E => line.move_to(line.len),
            key::PAGE_UP => state::scroll_up_page(),
            key::PAGE_DOWN => state::scroll_down_page(),
            CTRL_L if interactive => {
                state::clear();
                state::write(prompt);
                redraw_tail(line.buffer, 0, line.len, 0);
                move_right(line.pos);
            }
            key::UP if interactive => {
                let history_len = history::len();
                if history_len == 0 {
                    continue;
                }

                let next_index = match history_cursor {
                    Some(idx) if idx > 0 => idx - 1,
                    Some(idx) => idx,
                    None => history_len - 1,
                };

                if let Some(entry) = history::entry(next_index) {
                    history_cursor = Some(next_index);
                    replace_current_line(&mut line, &entry);
                }
            }
            key::DOWN if interactive => {
                let history_len = history::len();
                if history_len == 0 {
                    continue;
                }

                let next_cursor = match history_cursor {
                    Some(idx) if idx + 1 < history_len => Some(idx + 1),
                    _ => None,
                };

                history_cursor = next_cursor;
                if let Some(idx) = history_cursor {
                    if let Some(entry) = history::entry(idx) {
                        replace_current_line(&mut line, &entry);
                    }
                } else {
                    replace_current_line(&mut line, "");
                }
            }
            TAB if interactive => {
                // Completion works on the whole line, so it only runs with the cursor at the end.
                if line.pos != line.len {
                    continue;
                }
                if let Ok(current) = core::str::from_utf8(&line.buffer[..line.len]) {
                    if let Some(replacement) = completion::complete(current) {
                        history_cursor = None;
                        replace_current_line(&mut line, &replacement);
                    }
                }
            }
            key if key < 0x80 && !(key as u8).is_ascii_control() => {
                let byte = key as u8;
                if line.len < line.buffer.len() {
                    line.buffer.copy_within(line.pos..line.len, line.pos + 1);
                    line.buffer[line.pos] = byte;
                    line.len += 1;
                    line.pos += 1;
                    history_cursor = None;
                    state::write_byte(byte);
                    redraw_tail(line.buffer, line.pos, line.len, 0);
                }
            }
            _ => {}
        }
    }

    line.len
}

/// Replace the whole line with `entry` and put the cursor at its end.
fn replace_current_line(line: &mut Line, entry: &str) {
    move_left(line.pos);
    let old_len = line.len;
    line.len = 0;
    for &byte in entry.as_bytes().iter().take(line.buffer.len()) {
        line.buffer[line.len] = byte;
        line.len += 1;
        state::write_byte(byte);
    }
    line.pos = line.len;
    // Blank out what is left of a longer old line.
    let extra = old_len.saturating_sub(line.len);
    for _ in 0..extra {
        state::write_byte(b' ');
    }
    move_left(extra);
}

/// Write `buffer[from..len]` at the cursor, blank `extra` cells after it (characters that were
/// removed), and move the cursor back to where the text at `from` starts.
fn redraw_tail(buffer: &[u8], from: usize, len: usize, extra: usize) {
    for &byte in &buffer[from..len] {
        state::write_byte(byte);
    }
    for _ in 0..extra {
        state::write_byte(b' ');
    }
    move_left(len - from + extra);
}

fn move_left(cells: usize) {
    for _ in 0..cells {
        state::cursor_left();
    }
}

fn move_right(cells: usize) {
    for _ in 0..cells {
        state::cursor_right();
    }
}

/// Wait for the next key. This also runs inside a system call, where the CPU has turned
/// interrupts off; they are switched on while waiting (otherwise the key could never arrive)
/// and the previous state is restored afterwards.
fn read_key_blocking() -> u16 {
    use x86_64::instructions::interrupts;
    let were_enabled = interrupts::are_enabled();
    let key = loop {
        if let Some(key) = input_dequeue() {
            break key;
        }
        interrupts::enable_and_hlt();
    };
    if !were_enabled {
        interrupts::disable();
    }
    key
}

fn input_enqueue(key: u16) {
    with_input_queue(|head, tail, buffer| {
        let next = (*head + 1) % INPUT_QUEUE_SIZE;
        if next != *tail {
            buffer[*head] = key;
            *head = next;
        }
    });
}

fn input_dequeue() -> Option<u16> {
    let mut result = None;
    with_input_queue(|head, tail, buffer| {
        if *tail != *head {
            result = Some(buffer[*tail]);
            *tail = (*tail + 1) % INPUT_QUEUE_SIZE;
        }
    });
    result
}

/// The keyboard interrupt also takes this lock, so interrupts stay off while it is held
/// (same reason as the console lock).
fn with_input_queue<F>(f: F)
where
    F: FnOnce(&mut usize, &mut usize, &mut [u16; INPUT_QUEUE_SIZE]),
{
    x86_64::instructions::interrupts::without_interrupts(|| {
        while INPUT_LOCK
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }

        unsafe {
            f(
                &mut *core::ptr::addr_of_mut!(INPUT_HEAD),
                &mut *core::ptr::addr_of_mut!(INPUT_TAIL),
                &mut *core::ptr::addr_of_mut!(INPUT_BUFFER),
            );
        }

        INPUT_LOCK.store(false, Ordering::Release);
    })
}

mod history {
    use alloc::{
        collections::VecDeque,
        string::{String, ToString},
    };
    use spin::{Mutex, Once};

    const MAX_ENTRIES: usize = 64;

    struct History {
        entries: VecDeque<String>,
    }

    impl History {
        fn new() -> Self {
            Self {
                entries: VecDeque::new(),
            }
        }

        fn push(&mut self, command: &str) {
            let trimmed = command.trim();
            if trimmed.is_empty() {
                return;
            }

            if self
                .entries
                .back()
                .map(|last| last == trimmed)
                .unwrap_or(false)
            {
                return;
            }

            if self.entries.len() == MAX_ENTRIES {
                self.entries.pop_front();
            }

            self.entries.push_back(trimmed.to_string());
        }

        fn len(&self) -> usize {
            self.entries.len()
        }

        fn entry(&self, index: usize) -> Option<String> {
            self.entries.get(index).cloned()
        }
    }

    static STORAGE: Once<Mutex<History>> = Once::new();

    fn storage() -> &'static Mutex<History> {
        STORAGE.call_once(|| Mutex::new(History::new()))
    }

    pub fn push(command: &str) {
        storage().lock().push(command);
    }

    pub fn len() -> usize {
        storage().lock().len()
    }

    pub fn entry(index: usize) -> Option<String> {
        storage().lock().entry(index)
    }

    pub fn all() -> alloc::vec::Vec<String> {
        storage().lock().entries.iter().cloned().collect()
    }

    pub fn clear() {
        storage().lock().entries.clear();
    }
}

mod completion {
    use super::CompletionHandler;
    use alloc::string::String;
    use spin::Mutex;

    static HANDLER: Mutex<Option<CompletionHandler>> = Mutex::new(None);

    pub fn register(handler: CompletionHandler) {
        *HANDLER.lock() = Some(handler);
    }

    #[allow(dead_code)] // not called yet
    pub fn clear() {
        *HANDLER.lock() = None;
    }

    pub fn complete(line: &str) -> Option<String> {
        HANDLER
            .lock()
            .as_ref()
            .copied()
            .and_then(|handler| handler(line))
    }
}
