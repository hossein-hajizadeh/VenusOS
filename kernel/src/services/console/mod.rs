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
    clear_history, history_entries, push_history, read_line_plain, register_completion,
    LINE_END_OF_INPUT, LINE_INTERRUPTED,
};
pub use service::init;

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

/// Leave the screen to a program that draws on it, or take it back and show the text again.
pub fn set_graphics(on: bool) {
    console::set_graphics(on);
}

/// The text size of the screen: (columns, rows).
pub fn size() -> (usize, usize) {
    console::size()
}

pub fn write(text: &str) {
    state::write(text);
}
