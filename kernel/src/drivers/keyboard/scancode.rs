static mut SHIFT: bool = false;
static mut CTRL: bool = false;
static mut EXTENDED: bool = false;

pub enum KeyCode {
    Char(u8),
    PageUp,
    PageDown,
    CtrlC,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    Delete,
}

pub fn reset() {
    unsafe {
        SHIFT = false;
        CTRL = false;
        EXTENDED = false;
    }
}

pub fn decode(scancode: u8) -> Option<KeyCode> {
    unsafe {
        if scancode == 0xE0 {
            EXTENDED = true;
            return None;
        }

        let break_code = scancode & 0x80 != 0;
        let code = scancode & 0x7F;
        let extended = EXTENDED;

        if break_code {
            match code {
                0x2A | 0x36 => SHIFT = false,
                0x1D => CTRL = false,
                _ => {}
            }
            EXTENDED = false;
            return None;
        }

        EXTENDED = false;

        match (extended, code) {
            (true, 0x48) => Some(KeyCode::ArrowUp),
            (true, 0x50) => Some(KeyCode::ArrowDown),
            (true, 0x4B) => Some(KeyCode::ArrowLeft),
            (true, 0x4D) => Some(KeyCode::ArrowRight),
            (true, 0x47) => Some(KeyCode::Home),
            (true, 0x4F) => Some(KeyCode::End),
            (true, 0x53) => Some(KeyCode::Delete),
            _ => match code {
                0x2A | 0x36 => {
                    SHIFT = true;
                    None
                }
                0x1D => {
                    CTRL = true;
                    None
                }
                0x2E if CTRL => Some(KeyCode::CtrlC),
                0x49 => Some(KeyCode::PageUp),
                0x51 => Some(KeyCode::PageDown),
                _ => Some(KeyCode::Char(code)),
            },
        }
    }
}

pub fn shift() -> bool {
    unsafe { SHIFT }
}
