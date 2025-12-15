use crate::services::console;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;

static mut SHIFT: bool = false;
static mut EXTENDED: bool = false;
static mut CTRL_PRESSED: bool = false;

pub fn init() {
    unsafe {
        SHIFT = false;
        EXTENDED = false;
        CTRL_PRESSED = false;
    }
}

pub fn handle_interrupt() {
    if let Some(ch) = read_scancode_char() {
        console::push_input_char(ch as u8);
    }
}

fn read_scancode_char() -> Option<char> {
    if unsafe { inb(STATUS_PORT) & 0x01 } == 0 {
        return None;
    }
    let scancode = unsafe { inb(DATA_PORT) };
    translate_scancode(scancode)
}

fn translate_scancode(scancode: u8) -> Option<char> {
    unsafe {
        if scancode == 0xE0 {
            EXTENDED = true;
            return None;
        }

        let is_break = scancode & 0x80 != 0;
        let code = scancode & 0x7F;

        if is_break {
            if code == 0x2A || code == 0x36 {
                SHIFT = false;
            }
            if code == 0x1D {
                CTRL_PRESSED = false;
            }
            EXTENDED = false;
            return None;
        } else if code == 0x2A || code == 0x36 {
            SHIFT = true;
            return None;
        } else if code == 0x1D {
            CTRL_PRESSED = true;
            return None;
        }

        // Check for Ctrl+C combination
        if CTRL_PRESSED && code == 0x2E {
            // Ctrl+C detected - send ETX (End of Text) character
            return Some('\x03');
        }

        EXTENDED = false;
        scancode_to_char(code, SHIFT)
    }
}

fn scancode_to_char(code: u8, shift: bool) -> Option<char> {
    match code {
        0x02 => Some(if shift { '!' } else { '1' }),
        0x03 => Some(if shift { '@' } else { '2' }),
        0x04 => Some(if shift { '#' } else { '3' }),
        0x05 => Some(if shift { '$' } else { '4' }),
        0x06 => Some(if shift { '%' } else { '5' }),
        0x07 => Some(if shift { '^' } else { '6' }),
        0x08 => Some(if shift { '&' } else { '7' }),
        0x09 => Some(if shift { '*' } else { '8' }),
        0x0A => Some(if shift { '(' } else { '9' }),
        0x0B => Some(if shift { ')' } else { '0' }),
        0x0C => Some(if shift { '_' } else { '-' }),
        0x0D => Some(if shift { '+' } else { '=' }),
        0x0E => Some('\x08'),
        0x10 => Some(if shift { 'Q' } else { 'q' }),
        0x11 => Some(if shift { 'W' } else { 'w' }),
        0x12 => Some(if shift { 'E' } else { 'e' }),
        0x13 => Some(if shift { 'R' } else { 'r' }),
        0x14 => Some(if shift { 'T' } else { 't' }),
        0x15 => Some(if shift { 'Y' } else { 'y' }),
        0x16 => Some(if shift { 'U' } else { 'u' }),
        0x17 => Some(if shift { 'I' } else { 'i' }),
        0x18 => Some(if shift { 'O' } else { 'o' }),
        0x19 => Some(if shift { 'P' } else { 'p' }),
        0x1A => Some(if shift { '{' } else { '[' }),
        0x1B => Some(if shift { '}' } else { ']' }),
        0x1C => Some('\n'),
        0x1E => Some(if shift { 'A' } else { 'a' }),
        0x1F => Some(if shift { 'S' } else { 's' }),
        0x20 => Some(if shift { 'D' } else { 'd' }),
        0x21 => Some(if shift { 'F' } else { 'f' }),
        0x22 => Some(if shift { 'G' } else { 'g' }),
        0x23 => Some(if shift { 'H' } else { 'h' }),
        0x24 => Some(if shift { 'J' } else { 'j' }),
        0x25 => Some(if shift { 'K' } else { 'k' }),
        0x26 => Some(if shift { 'L' } else { 'l' }),
        0x27 => Some(if shift { ':' } else { ';' }),
        0x28 => Some(if shift { '"' } else { '\'' }),
        0x29 => Some(if shift { '~' } else { '`' }),
        0x2B => Some(if shift { '|' } else { '\\' }),
        0x2C => Some(if shift { 'Z' } else { 'z' }),
        0x2D => Some(if shift { 'X' } else { 'x' }),
        0x2E => Some(if shift { 'C' } else { 'c' }),
        0x2F => Some(if shift { 'V' } else { 'v' }),
        0x30 => Some(if shift { 'B' } else { 'b' }),
        0x31 => Some(if shift { 'N' } else { 'n' }),
        0x32 => Some(if shift { 'M' } else { 'm' }),
        0x33 => Some(if shift { '<' } else { ',' }),
        0x34 => Some(if shift { '>' } else { '.' }),
        0x35 => Some(if shift { '?' } else { '/' }),

        0x39 => Some(' '),
        // Page keys only
        0x49 => Some('\x12'), // Page Up
        0x51 => Some('\x13'), // Page Down
        _ => None,
    }
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx", out("al") value, in("dx") port);
    value
}
