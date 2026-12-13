use core::ptr;

use spin::Once;

use crate::bootinfo::FramebufferInfo;

use super::font::{self, GLYPH_HEIGHT, GLYPH_WIDTH};

pub const FB_CELL_W: usize = GLYPH_WIDTH;
pub const FB_CELL_H: usize = GLYPH_HEIGHT;

/// The 16 colours of VGA text mode, as 0xRRGGBB: black, blue, green, cyan, red, magenta, brown,
/// light grey, then the bright forms of each. A cell's colour byte picks two of them.
pub const PALETTE: [u32; 16] = [
    0x00_0000, 0x00_00AA, 0x00_AA00, 0x00_AAAA, 0xAA_0000, 0xAA_00AA, 0xAA_5500, 0xAA_AAAA,
    0x55_5555, 0x55_55FF, 0x55_FF55, 0x55_FFFF, 0xFF_5555, 0xFF_55FF, 0xFF_FF55, 0xFF_FFFF,
];

/// Where the screen's memory is and how it is laid out, for programs that draw (`/dev/fb0`).
/// A pixel is 0xRRGGBB, in 3 or 4 bytes.
#[derive(Clone, Copy)]
pub struct Screen {
    pub addr: u64,
    /// Bytes from one row to the next.
    pub pitch: usize,
    pub width: usize,
    pub height: usize,
    pub bytes_per_pixel: usize,
}

static SCREEN: Once<Screen> = Once::new();

impl Screen {
    pub fn size(&self) -> u64 {
        (self.pitch * self.height) as u64
    }
}

/// The screen, unless it is in VGA text mode.
pub fn screen() -> Option<Screen> {
    SCREEN.get().copied()
}

/// True if physical address `addr` is in the screen's memory. Such pages can be mapped into a
/// program, but they are not RAM and must never go to the frame allocator.
pub fn contains(addr: u64) -> bool {
    const PAGE_MASK: u64 = 0xFFF;
    screen().is_some_and(|screen| {
        let end = (screen.addr + screen.size() + PAGE_MASK) & !PAGE_MASK;
        (screen.addr & !PAGE_MASK..end).contains(&addr)
    })
}

/// Make the whole screen black.
pub fn clear(fb: &Framebuffer) {
    unsafe { ptr::write_bytes(fb.addr, 0, fb.pitch * fb.height) };
}

pub struct Framebuffer {
    pub addr: *mut u8,
    pub pitch: usize,
    pub width: usize,
    pub height: usize,
    pub bpp: usize,
    pub cell_w: usize,
    pub cell_h: usize,
}

pub struct FramebufferInit {
    pub fb: Framebuffer,
    pub cols: usize,
    pub rows: usize,
}

pub fn init(info: FramebufferInfo) -> Option<FramebufferInit> {
    if info.addr == 0 || info.pitch == 0 || info.width == 0 || info.height == 0 {
        return None;
    }
    if info.typ != 1 {
        return None;
    }
    if info.bpp != 32 && info.bpp != 24 {
        return None;
    }

    let cols = info.width as usize / FB_CELL_W;
    let rows = info.height as usize / FB_CELL_H;
    let fb = Framebuffer {
        addr: info.addr as *mut u8,
        pitch: info.pitch as usize,
        width: info.width as usize,
        height: info.height as usize,
        bpp: info.bpp as usize,
        cell_w: FB_CELL_W,
        cell_h: FB_CELL_H,
    };

    SCREEN.call_once(|| Screen {
        addr: info.addr,
        pitch: fb.pitch,
        width: fb.width,
        height: fb.height,
        bytes_per_pixel: fb.bpp / 8,
    });
    Some(FramebufferInit { fb, cols, rows })
}

pub fn scroll_up(fb: &Framebuffer, rows: usize) {
    let active_height = (rows * fb.cell_h).min(fb.height);
    if active_height <= fb.cell_h {
        return;
    }

    let row_bytes = fb.pitch;
    let move_bytes = row_bytes * (active_height - fb.cell_h);
    unsafe {
        ptr::copy(fb.addr.add(row_bytes * fb.cell_h), fb.addr, move_bytes);
        let clear_start = row_bytes * (active_height - fb.cell_h);
        for y in 0..fb.cell_h {
            ptr::write_bytes(fb.addr.add(clear_start + y * row_bytes), 0, row_bytes);
        }
    }
}

/// Draw character `byte` in a cell. `color` is a VGA attribute byte: the foreground colour
/// in the low four bits, the background in the high four (indexes into `PALETTE`).
pub fn draw_cell(fb: &Framebuffer, row: usize, col: usize, byte: u8, color: u8) {
    let base_x = col * fb.cell_w;
    let base_y = row * fb.cell_h;
    if base_x >= fb.width || base_y >= fb.height {
        return;
    }

    let fg = PALETTE[(color & 0x0F) as usize];
    let bg = PALETTE[(color >> 4) as usize];
    let glyph = font::glyph(byte);
    for (y, bits) in glyph.iter().enumerate() {
        for x in 0..GLYPH_WIDTH {
            let on = (bits >> (7 - x)) & 1 == 1;
            put_pixel(fb, base_x + x, base_y + y, if on { fg } else { bg });
        }
    }
}

fn put_pixel(fb: &Framebuffer, x: usize, y: usize, color: u32) {
    if x >= fb.width || y >= fb.height {
        return;
    }
    let bytes_per_pixel = fb.bpp / 8;
    let offset = y * fb.pitch + x * bytes_per_pixel;
    unsafe {
        let ptr = fb.addr.add(offset);
        if bytes_per_pixel == 4 {
            (ptr as *mut u32).write_volatile(color);
        } else {
            let b = (color & 0xFF) as u8;
            let g = ((color >> 8) & 0xFF) as u8;
            let r = ((color >> 16) & 0xFF) as u8;
            ptr.write_volatile(b);
            ptr.add(1).write_volatile(g);
            ptr.add(2).write_volatile(r);
        }
    }
}
