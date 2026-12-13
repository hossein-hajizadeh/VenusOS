//! The PS/2 keyboard: scan codes in, keys out to the input queue.
//!
//! - every key a terminal knows: letters with Shift and Caps Lock, Ctrl+letter (the control
//!   codes 1-26), Esc, F1-F12, the arrow and editing block, the number keypad with Num Lock;
//!   the lock keys switch their lights;
//! - Alt+key sends Esc and then the key, as Linux terminals do;
//! - Shift+PgUp / Shift+PgDn scroll the screen back and forth, whoever is reading the keys;
//! - Ctrl+Alt+Del restarts the computer.

mod layout;
mod scancode;

use crate::{
    arch,
    input::{self, key},
};

pub fn init() {
    scancode::reset();
}

/// One byte from the PS/2 controller that belongs to the keyboard (see `drivers::ps2`).
pub fn handle_byte(byte: u8) {
    let Some(press) = scancode::decode(byte) else {
        return;
    };
    let m = scancode::modifiers();
    let Some(pressed) = layout::map(press, &m) else {
        return;
    };

    if m.ctrl && m.alt && pressed == key::DELETE {
        arch::reboot();
    }
    if m.shift && (pressed == key::PAGE_UP || pressed == key::PAGE_DOWN) {
        input::scroll_page(pressed == key::PAGE_UP);
        return;
    }
    if m.alt && pressed < 0x100 {
        input::push(0x1B);
    }
    input::push(pressed);
}
