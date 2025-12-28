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

pub fn write_cell(row: usize, col: usize, byte: u8, color: u8) {
    if row >= VGA_HEIGHT || col >= VGA_WIDTH {
        return;
    }
    let entry = ((color as u16) << 8) | byte as u16;
    unsafe {
        VGA_BUFFER.add(row * VGA_WIDTH + col).write_volatile(entry);
    }
}

pub fn invert_cell(row: usize, col: usize) {
    if row >= VGA_HEIGHT || col >= VGA_WIDTH {
        return;
    }
    unsafe {
        let cell = VGA_BUFFER.add(row * VGA_WIDTH + col).read_volatile();
        let byte = (cell & 0x00FF) as u8;
        let attr = (cell >> 8) as u8;
        let blink = attr & 0x80;
        let fg = attr & 0x0F;
        let bg = (attr & 0x70) >> 4;
        let new_attr = blink | (fg << 4) | bg;
        let new_cell = ((new_attr as u16) << 8) | byte as u16;
        VGA_BUFFER
            .add(row * VGA_WIDTH + col)
            .write_volatile(new_cell);
    }
}

pub fn restore_cell(row: usize, col: usize, color: u8) {
    if row >= VGA_HEIGHT || col >= VGA_WIDTH {
        return;
    }
    unsafe {
        let cell = VGA_BUFFER.add(row * VGA_WIDTH + col).read_volatile();
        let byte = (cell & 0x00FF) as u8;
        let new_cell = ((color as u16) << 8) | byte as u16;
        VGA_BUFFER
            .add(row * VGA_WIDTH + col)
            .write_volatile(new_cell);
    }
}
