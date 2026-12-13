//! What the user types, between the drivers and whoever reads it.
//!
//! The keyboard and the serial port put keys into one queue; the console's line editor and the
//! terminal of C programs take them out. The drivers also have two things to show at once,
//! whoever is reading: scrolling the screen and the mouse pointer. The console does that
//! through [`ScreenHooks`], so the drivers do not need to know it.

use spin::Once;
use x86_64::instructions::interrupts;

use crate::sync::IrqMutex;

/// What the queue holds: a typed byte (0-255: characters, and the control codes of
/// Ctrl+letter, Esc, Enter, Tab, Backspace), or one of these keys that type nothing.
/// A program in raw mode gets them as the escape sequences a Linux terminal sends (see
/// `syscall::linux::terminal`).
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

const QUEUE_SIZE: usize = 256;

struct Queue {
    keys: [u16; QUEUE_SIZE],
    head: usize,
    tail: usize,
}

static QUEUE: IrqMutex<Queue> = IrqMutex::new(Queue {
    keys: [0; QUEUE_SIZE],
    head: 0,
    tail: 0,
});

/// Add a key: a byte, or one of the codes in [`key`]. It is dropped if the queue is full.
pub fn push(key: u16) {
    let mut queue = QUEUE.lock();
    let head = queue.head;
    let next = (head + 1) % QUEUE_SIZE;
    if next != queue.tail {
        queue.keys[head] = key;
        queue.head = next;
    }
}

/// The next key typed, if one is waiting: no waiting, no echo, no line editing.
pub fn read_key() -> Option<u16> {
    let mut queue = QUEUE.lock();
    let tail = queue.tail;
    if tail == queue.head {
        return None;
    }
    queue.tail = (tail + 1) % QUEUE_SIZE;
    Some(queue.keys[tail])
}

/// Wait for the next key. This also runs inside a system call, where the CPU has turned
/// interrupts off; they are switched on while waiting (otherwise the key could never arrive)
/// and the previous state is restored afterwards.
pub fn wait_key() -> u16 {
    let were_enabled = interrupts::are_enabled();
    let key = loop {
        if let Some(key) = read_key() {
            break key;
        }
        crate::scheduler::halt();
        crate::process::end_if_killed();
    };
    if !were_enabled {
        interrupts::disable();
    }
    key
}

/// True if a key was typed and not read yet. Nothing is taken from the queue.
pub fn has_input() -> bool {
    let queue = QUEUE.lock();
    queue.head != queue.tail
}

/// Throw away the keys typed but not read yet.
pub fn discard() {
    while read_key().is_some() {}
}

/// What the screen does for the drivers. Both run inside an interrupt.
pub struct ScreenHooks {
    /// Scroll back (`true`) or forward one page.
    pub scroll_page: fn(bool),
    /// Move the mouse pointer from a (row, column), if it was shown, to another.
    pub move_pointer: fn(Option<(usize, usize)>, (usize, usize)),
}

static SCREEN: Once<ScreenHooks> = Once::new();

pub fn set_screen_hooks(hooks: ScreenHooks) {
    SCREEN.call_once(|| hooks);
}

pub fn scroll_page(up: bool) {
    if let Some(screen) = SCREEN.get() {
        (screen.scroll_page)(up);
    }
}

pub fn move_pointer(from: Option<(usize, usize)>, to: (usize, usize)) {
    if let Some(screen) = SCREEN.get() {
        (screen.move_pointer)(from, to);
    }
}
