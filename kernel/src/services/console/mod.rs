pub mod capture;
mod client;
mod console;
mod input;
mod service;
mod state;
mod style;

use crate::bootinfo::FramebufferInfo;
pub use client::ConsoleClient;
pub use input::{
    clear_history, discard_input, has_input, history_entries, key, push_history, push_input_char,
    push_input_key, read_key, read_line_plain, register_completion, scroll_page, LINE_END_OF_INPUT,
    LINE_INTERRUPTED,
};
pub use service::init;
pub use state::invert_cell;
pub use state::restore_cell;

pub fn client() -> Option<ConsoleClient> {
    ConsoleClient::connect().ok()
}

pub fn init_framebuffer(info: FramebufferInfo) {
    state::init_framebuffer(info);
}

#[allow(dead_code)] // not called yet
pub fn disable_framebuffer() {
    state::disable_framebuffer();
}

/// The text size of the screen: (columns, rows).
pub fn size() -> (usize, usize) {
    console::size()
}

pub fn write(text: &str) {
    state::write(text);
}

pub fn write_line(text: &str) {
    state::write_line(text);
}
