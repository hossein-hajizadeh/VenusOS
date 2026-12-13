use crate::bootinfo::FramebufferInfo;
use crate::drivers::display::framebuffer;
use crate::services::console::console;

pub(super) fn init_framebuffer(info: FramebufferInfo) {
    if let Some(init) = framebuffer::init(info) {
        console::enable_framebuffer(init);
    }
}

pub(super) fn init_vga() {
    console::init_vga();
}

#[allow(dead_code)] // not called yet
pub(super) fn disable_framebuffer() {
    console::disable_framebuffer();
}

// PUBLIC API

pub(super) fn clear() {
    console::with_console(|c| c.clear());
}

pub(super) fn clear_row(row: usize) {
    console::with_console(|c| c.clear_row(row));
}

pub(super) fn set_position(row: usize, col: usize) {
    console::with_console(|c| c.set_position(row, col));
}

pub(super) fn write(s: &str) {
    console::with_console(|c| c.write_str(s));
}

pub(super) fn write_line(s: &str) {
    console::with_console(|c| {
        c.write_str(s);
        c.newline();
    });
}

pub(super) fn writeline(s: &str) {
    console::with_console(|c| {
        if c.col() != 0 {
            c.newline();
        }
        c.write_str(s);
        c.newline();
    });
}

pub(super) fn write_str_at(row: usize, col: usize, s: &str) {
    console::with_console(|c| c.write_str_at(row, col, s));
}

pub(super) fn write_char_at(row: usize, col: usize, ch: char) {
    console::with_console(|c| c.write_char_at(row, col, ch));
}

pub(super) fn blink() {
    console::blink();
}

pub(super) fn show_cursor() {
    console::with_console(|c| c.show_cursor());
}

pub(super) fn hide_cursor() {
    console::with_console(|c| c.hide_cursor());
}

pub(super) fn invert_cell(row: usize, col: usize) {
    console::with_console(|c| c.invert_cell(row, col));
}

pub(super) fn restore_cell(row: usize, col: usize) {
    console::with_console(|c| c.restore_cell(row, col));
}

pub(super) fn cursor_left() {
    console::with_console(|c| c.cursor_left());
}

pub(super) fn cursor_right() {
    console::with_console(|c| c.cursor_right());
}

pub(super) fn write_byte(byte: u8) {
    console::with_console(|c| c.write_byte(byte));
}

pub(super) fn scroll_up_page() {
    console::with_console(|c| c.scroll_up_page());
}

pub(super) fn scroll_down_page() {
    console::with_console(|c| c.scroll_down_page());
}
