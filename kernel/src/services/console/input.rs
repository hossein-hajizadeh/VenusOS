use alloc::string::String;
use core::hint::spin_loop;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::services::console::state;

const INPUT_QUEUE_SIZE: usize = 256;
const HISTORY_UP: u8 = 0x11;
const HISTORY_DOWN: u8 = 0x14;
const TAB_KEY: u8 = b'\t';
// Sent by the keyboard driver for the line editing keys (see drivers/keyboard/layout.rs).
const KEY_HOME: u8 = 0x01;
const KEY_LEFT: u8 = 0x02;
const KEY_DELETE: u8 = 0x04;
const KEY_END: u8 = 0x05;
const KEY_RIGHT: u8 = 0x06;

static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
static mut INPUT_BUFFER: [u8; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
static mut INPUT_HEAD: usize = 0;
static mut INPUT_TAIL: usize = 0;

// PUBLIC API

pub fn push_input_char(byte: u8) {
    match byte {
        0x12 => {
            state::scroll_up_page();
            return;
        }
        0x13 => {
            state::scroll_down_page();
            return;
        }
        _ => {}
    }

    input_enqueue(byte);
}

pub fn push_history(command: &str) {
    history::push(command);
}

pub type CompletionHandler = fn(&str) -> Option<String>;

pub fn register_completion(handler: CompletionHandler) {
    completion::register(handler);
}

#[allow(dead_code)] // not called yet
pub fn clear_completion() {
    completion::clear();
}

pub fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
    state::write(prompt);
    read_into(buffer, true)
}

/// Read one line for a user program: echo and line editing work, but there is no shell
/// history or tab completion. Returns the number of bytes stored (without the newline).
pub fn read_line_plain(buffer: &mut [u8]) -> usize {
    read_into(buffer, false)
}

/// The next key typed, if one is waiting: no waiting, no echo, no line editing. For a program
/// that reads single keys (a terminal in raw mode). The line editing keys come as the codes the
/// keyboard driver gives them (see drivers/keyboard/layout.rs).
pub fn read_key() -> Option<u8> {
    input_dequeue()
}

/// Throw away the keys typed but not read yet.
pub fn discard_input() {
    while input_dequeue().is_some() {}
}

// INTERNAL

/// Read a line with simple editing. `len` is the length of the text, `pos` is where the cursor
/// is in it. Left/Right/Home/End move the cursor; typing inserts at the cursor; Backspace and
/// Delete remove the character before or under it.
fn read_into(buffer: &mut [u8], interactive: bool) -> usize {
    let mut len = 0usize;
    let mut pos = 0usize;
    let mut history_cursor: Option<usize> = None;

    loop {
        state::show_cursor();
        let byte = read_char_blocking();
        state::hide_cursor();
        match byte {
            b'\n' => {
                move_right(len - pos);
                state::write_byte(b'\n');
                break;
            }
            b'\x03' => {
                move_right(len - pos);
                buffer[0] = b'\x03';
                state::write("^C\n");
                return 1;
            }
            b'\x08' | 0x7F => {
                if pos > 0 {
                    buffer.copy_within(pos..len, pos - 1);
                    len -= 1;
                    pos -= 1;
                    history_cursor = None;
                    move_left(1);
                    redraw_tail(buffer, pos, len, 1);
                }
            }
            KEY_DELETE => {
                if pos < len {
                    buffer.copy_within(pos + 1..len, pos);
                    len -= 1;
                    history_cursor = None;
                    redraw_tail(buffer, pos, len, 1);
                }
            }
            KEY_LEFT => {
                if pos > 0 {
                    pos -= 1;
                    move_left(1);
                }
            }
            KEY_RIGHT => {
                if pos < len {
                    pos += 1;
                    move_right(1);
                }
            }
            KEY_HOME => {
                move_left(pos);
                pos = 0;
            }
            KEY_END => {
                move_right(len - pos);
                pos = len;
            }
            HISTORY_UP if interactive => {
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
                    replace_current_line(buffer, &mut len, &mut pos, &entry);
                }
            }
            HISTORY_DOWN if interactive => {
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
                        replace_current_line(buffer, &mut len, &mut pos, &entry);
                    }
                } else {
                    replace_current_line(buffer, &mut len, &mut pos, "");
                }
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                if len < buffer.len() {
                    buffer.copy_within(pos..len, pos + 1);
                    buffer[pos] = byte;
                    len += 1;
                    pos += 1;
                    history_cursor = None;
                    state::write_byte(byte);
                    redraw_tail(buffer, pos, len, 0);
                }
            }
            TAB_KEY if interactive => {
                // Completion works on the whole line, so it only runs with the cursor at the end.
                if pos != len {
                    continue;
                }
                if let Ok(current) = core::str::from_utf8(&buffer[..len]) {
                    if let Some(replacement) = completion::complete(current) {
                        history_cursor = None;
                        replace_current_line(buffer, &mut len, &mut pos, &replacement);
                    }
                }
            }
            _ => {}
        }
    }

    len
}

/// Replace the whole line with `entry` and put the cursor at its end.
fn replace_current_line(buffer: &mut [u8], len: &mut usize, pos: &mut usize, entry: &str) {
    move_left(*pos);
    let old_len = *len;
    *len = 0;
    for &byte in entry.as_bytes().iter().take(buffer.len()) {
        buffer[*len] = byte;
        *len += 1;
        state::write_byte(byte);
    }
    *pos = *len;
    // Blank out what is left of a longer old line.
    let extra = old_len.saturating_sub(*len);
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
fn read_char_blocking() -> u8 {
    use x86_64::instructions::interrupts;
    let were_enabled = interrupts::are_enabled();
    let byte = loop {
        if let Some(b) = input_dequeue() {
            break b;
        }
        interrupts::enable_and_hlt();
    };
    if !were_enabled {
        interrupts::disable();
    }
    byte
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

/// The keyboard interrupt also takes this lock, so interrupts stay off while it is held
/// (same reason as the console lock).
fn with_input_queue<F>(f: F)
where
    F: FnOnce(&mut usize, &mut usize, &mut [u8; INPUT_QUEUE_SIZE]),
{
    x86_64::instructions::interrupts::without_interrupts(|| {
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
