use x86_64::instructions::port::Port;

const VGA_BUFFER: *mut u16 = 0xb8000 as *mut u16;
pub const VGA_WIDTH: usize = 80;
pub const VGA_HEIGHT: usize = 25;
const VGA_CRTC_INDEX: u16 = 0x3D4;
const VGA_CRTC_DATA: u16 = 0x3D5;
const CURSOR_START: u8 = 0x0A;

pub fn disable_hw_cursor() {
    unsafe {
        let mut index = Port::<u8>::new(VGA_CRTC_INDEX);
        let mut data = Port::<u8>::new(VGA_CRTC_DATA);
        index.write(CURSOR_START);
        let current = data.read();
        data.write(current | 0x20);
    }
}

/// Write a character and its colour (foreground in the low four bits, background in the high
/// four). The top bit makes the cell blink in text mode, so a bright background shows as the
/// normal one.
pub fn write_cell(row: usize, col: usize, byte: u8, color: u8) {
    if row >= VGA_HEIGHT || col >= VGA_WIDTH {
        return;
    }
    let color = color & 0x7F;
    let entry = ((color as u16) << 8) | byte as u16;
    unsafe {
        VGA_BUFFER.add(row * VGA_WIDTH + col).write_volatile(entry);
    }
}
