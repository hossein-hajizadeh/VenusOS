use core::ptr;

use crate::bootinfo::FramebufferInfo;

use super::font::{self, GLYPH_HEIGHT, GLYPH_WIDTH};

pub const FB_CELL_W: usize = GLYPH_WIDTH;
pub const FB_CELL_H: usize = GLYPH_HEIGHT;

const FB_FG: u32 = 0x00FF_FFFF;
const FB_BG: u32 = 0x0000_0000;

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

pub fn draw_cell(fb: &Framebuffer, row: usize, col: usize, byte: u8, invert: bool) {
    let base_x = col * fb.cell_w;
    let base_y = row * fb.cell_h;
    if base_x >= fb.width || base_y >= fb.height {
        return;
    }

    let (fg, bg) = if invert {
        (FB_BG, FB_FG)
    } else {
        (FB_FG, FB_BG)
    };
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
