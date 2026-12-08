//! Scan codes (set 1) to key presses, and the state of the modifier and lock keys.
//!
//! The keyboard sends one byte when a key goes down (the make code) and the same byte with bit
//! 7 set when it comes up (the break code). Keys added after the first PC keyboard (the arrow
//! block, right Ctrl and Alt, keypad Enter and /) send 0xE0 first. Pause sends a six-byte
//! sequence starting with 0xE1 and has no break code. The keyboard also answers commands (such
//! as setting the lights) with 0xFA (acknowledge) or 0xFE (send again).

use spin::Mutex;

use crate::drivers::ps2;

/// A key that went down: its scan code, and whether 0xE0 came before it.
#[derive(Clone, Copy)]
pub struct Press {
    pub code: u8,
    pub extended: bool,
}

/// Which modifier keys are held and which lock keys are on.
#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

struct State {
    extended: bool,
    /// Bytes still to drop from the Pause sequence.
    skip: u8,
    left_shift: bool,
    right_shift: bool,
    left_ctrl: bool,
    right_ctrl: bool,
    left_alt: bool,
    right_alt: bool,
    caps_lock: bool,
    num_lock: bool,
    scroll_lock: bool,
}

impl State {
    const fn new() -> Self {
        Self {
            extended: false,
            skip: 0,
            left_shift: false,
            right_shift: false,
            left_ctrl: false,
            right_ctrl: false,
            left_alt: false,
            right_alt: false,
            caps_lock: false,
            num_lock: false,
            scroll_lock: false,
        }
    }
}

/// Only the keyboard interrupt (and `reset`, before interrupts are on) touches this.
static STATE: Mutex<State> = Mutex::new(State::new());

const ACK: u8 = 0xFA;
const RESEND: u8 = 0xFE;
const SET_LEDS: u8 = 0xED;

pub fn reset() {
    *STATE.lock() = State::new();
}

pub fn modifiers() -> Modifiers {
    let s = STATE.lock();
    Modifiers {
        shift: s.left_shift || s.right_shift,
        ctrl: s.left_ctrl || s.right_ctrl,
        alt: s.left_alt || s.right_alt,
        caps_lock: s.caps_lock,
        num_lock: s.num_lock,
    }
}

/// Feed one byte from the keyboard. Returns a key press, or None for a byte that only changes
/// the state (a modifier, a lock key, a key coming up, a prefix).
pub fn decode(byte: u8) -> Option<Press> {
    let mut s = STATE.lock();

    if s.skip > 0 {
        s.skip -= 1;
        return None;
    }
    match byte {
        0xE0 => {
            s.extended = true;
            return None;
        }
        0xE1 => {
            s.skip = 5;
            return None;
        }
        ACK | RESEND => return None,
        _ => {}
    }

    let extended = core::mem::take(&mut s.extended);
    let down = byte & 0x80 == 0;
    let code = byte & 0x7F;

    match (extended, code) {
        // Print Screen and the arrow block can send a "fake" Shift after 0xE0; it is not one.
        (true, 0x2A) | (true, 0x36) => {}
        (false, 0x2A) => s.left_shift = down,
        (false, 0x36) => s.right_shift = down,
        (false, 0x1D) => s.left_ctrl = down,
        (true, 0x1D) => s.right_ctrl = down,
        (false, 0x38) => s.left_alt = down,
        (true, 0x38) => s.right_alt = down,
        (false, 0x3A) => {
            if down {
                s.caps_lock = !s.caps_lock;
                set_leds(&s);
            }
        }
        (false, 0x45) => {
            if down {
                s.num_lock = !s.num_lock;
                set_leds(&s);
            }
        }
        (false, 0x46) => {
            if down {
                s.scroll_lock = !s.scroll_lock;
                set_leds(&s);
            }
        }
        _ if down => return Some(Press { code, extended }),
        _ => {}
    }
    None
}

/// Switch the Caps Lock, Num Lock and Scroll Lock lights to match the state. The keyboard
/// answers each byte with 0xFA, which `decode` drops.
fn set_leds(s: &State) {
    let leds = (s.scroll_lock as u8) | (s.num_lock as u8) << 1 | (s.caps_lock as u8) << 2;
    ps2::send_to_keyboard(SET_LEDS);
    ps2::send_to_keyboard(leds);
}
