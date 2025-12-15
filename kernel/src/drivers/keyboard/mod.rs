mod layout;
mod scancode;

use crate::services::console;

pub fn init() {
    scancode::reset();
}

pub fn handle_interrupt() {
    if let Some(sc) = read_scancode() {
        if let Some(code) = scancode::decode(sc) {
            if let Some(ch) = layout::map(code) {
                console::push_input_char(ch as u8);
            }
        }
    }
}

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;

fn read_scancode() -> Option<u8> {
    unsafe {
        if inb(STATUS_PORT) & 0x01 == 0 {
            return None;
        }
        Some(inb(DATA_PORT))
    }
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx", out("al") value, in("dx") port);
    value
}
