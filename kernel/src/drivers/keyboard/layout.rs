//! The US keyboard layout: which key a scan code is, with Shift, Ctrl, Caps Lock and Num Lock
//! taken into account. A key that types a character gives that byte; the others give one of
//! the codes in `console::key`.

use super::scancode::{Modifiers, Press};
use crate::services::console::key;

/// The key that `press` stands for, or None for a key that does nothing.
pub fn map(press: Press, m: &Modifiers) -> Option<u16> {
    if press.extended {
        return extended_key(press.code);
    }
    if let Some(key) = keypad_key(press.code, m) {
        return Some(key);
    }
    match press.code {
        0x01 => return Some(0x1B), // Esc
        0x3B..=0x44 => return Some(key::F1 + (press.code - 0x3B) as u16),
        0x57 => return Some(key::F1 + 10),
        0x58 => return Some(key::F1 + 11),
        _ => {}
    }
    let mut ch = character(press.code, m.shift)?;
    if m.caps_lock && ch.is_ascii_alphabetic() {
        ch = if m.shift {
            ch.to_ascii_lowercase()
        } else {
            ch.to_ascii_uppercase()
        };
    }
    if m.ctrl {
        return control(ch).map(u16::from);
    }
    Some(ch as u16)
}

/// Keys sent with 0xE0 in front: the arrow and editing block, keypad Enter and /.
fn extended_key(code: u8) -> Option<u16> {
    Some(match code {
        0x48 => key::UP,
        0x50 => key::DOWN,
        0x4B => key::LEFT,
        0x4D => key::RIGHT,
        0x47 => key::HOME,
        0x4F => key::END,
        0x49 => key::PAGE_UP,
        0x51 => key::PAGE_DOWN,
        0x52 => key::INSERT,
        0x53 => key::DELETE,
        0x1C => b'\n' as u16, // keypad Enter
        0x35 => b'/' as u16,  // keypad /
        _ => return None,
    })
}

/// The number keypad: digits with Num Lock on (Shift turns that around), the editing keys
/// with it off.
fn keypad_key(code: u8, m: &Modifiers) -> Option<u16> {
    let (digit, other) = match code {
        0x47 => (b'7', Some(key::HOME)),
        0x48 => (b'8', Some(key::UP)),
        0x49 => (b'9', Some(key::PAGE_UP)),
        0x4B => (b'4', Some(key::LEFT)),
        0x4C => (b'5', None),
        0x4D => (b'6', Some(key::RIGHT)),
        0x4F => (b'1', Some(key::END)),
        0x50 => (b'2', Some(key::DOWN)),
        0x51 => (b'3', Some(key::PAGE_DOWN)),
        0x52 => (b'0', Some(key::INSERT)),
        0x53 => (b'.', Some(key::DELETE)),
        0x37 => return Some(b'*' as u16),
        0x4A => return Some(b'-' as u16),
        0x4E => return Some(b'+' as u16),
        _ => return None,
    };
    if m.num_lock != m.shift {
        Some(digit as u16)
    } else {
        other
    }
}

/// What Ctrl with a key types, as on every terminal: Ctrl+A is 1 ... Ctrl+Z is 26, and
/// Ctrl+[ \ ] are 27, 28, 29 (Ctrl+[ is the same as Esc). Ctrl+Space is 0.
fn control(ch: u8) -> Option<u8> {
    match ch {
        b'a'..=b'z' | b'A'..=b'Z' => Some(ch.to_ascii_lowercase() - b'a' + 1),
        b'[' => Some(0x1B),
        b'\\' => Some(0x1C),
        b']' => Some(0x1D),
        b' ' => Some(0x00),
        // Enter, Tab and Backspace stay what they are.
        b'\n' | b'\t' | 0x08 => Some(ch),
        _ => None,
    }
}

/// The character a key of the main block types.
fn character(code: u8, shift: bool) -> Option<u8> {
    let pick = |normal: u8, shifted: u8| Some(if shift { shifted } else { normal });
    match code {
        // Number row
        0x02 => pick(b'1', b'!'),
        0x03 => pick(b'2', b'@'),
        0x04 => pick(b'3', b'#'),
        0x05 => pick(b'4', b'$'),
        0x06 => pick(b'5', b'%'),
        0x07 => pick(b'6', b'^'),
        0x08 => pick(b'7', b'&'),
        0x09 => pick(b'8', b'*'),
        0x0A => pick(b'9', b'('),
        0x0B => pick(b'0', b')'),
        0x0C => pick(b'-', b'_'),
        0x0D => pick(b'=', b'+'),

        // Symbols
        0x1A => pick(b'[', b'{'),
        0x1B => pick(b']', b'}'),
        0x27 => pick(b';', b':'),
        0x28 => pick(b'\'', b'"'),
        0x29 => pick(b'`', b'~'),
        0x2B => pick(b'\\', b'|'),
        0x33 => pick(b',', b'<'),
        0x34 => pick(b'.', b'>'),
        0x35 => pick(b'/', b'?'),

        // Control keys
        0x0E => Some(0x08),  // Backspace
        0x1C => Some(b'\n'), // Enter
        0x39 => Some(b' '),
        0x0F => Some(b'\t'),

        // Letters, row by row
        0x10..=0x19 => pick_letter(b"qwertyuiop"[(code - 0x10) as usize], shift),
        0x1E..=0x26 => pick_letter(b"asdfghjkl"[(code - 0x1E) as usize], shift),
        0x2C..=0x32 => pick_letter(b"zxcvbnm"[(code - 0x2C) as usize], shift),

        _ => None,
    }
}

fn pick_letter(ch: u8, shift: bool) -> Option<u8> {
    Some(if shift { ch.to_ascii_uppercase() } else { ch })
}
