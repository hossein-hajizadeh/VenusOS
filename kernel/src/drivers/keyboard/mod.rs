mod layout;
mod scancode;

use crate::services::console;

pub fn init() {
    scancode::reset();
}

/// One byte from the PS/2 controller that belongs to the keyboard (see `drivers::ps2`).
pub fn handle_byte(sc: u8) {
    if let Some(code) = scancode::decode(sc) {
        if let Some(ch) = layout::map(code) {
            console::push_input_char(ch as u8);
        }
    }
}
