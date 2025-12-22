mod client;
mod input;
mod service;
mod state;

pub use client::ConsoleClient;
pub use input::{clear_completion, push_history, push_input_char, register_completion};
pub use service::init;
pub use state::invert_cell;
pub use state::restore_cell;

pub fn client() -> Option<ConsoleClient> {
    ConsoleClient::connect().ok()
}

pub fn write(text: &str) {
    state::write(text);
}

pub fn write_line(text: &str) {
    state::write_line(text);
}

pub fn writeline(text: &str) {
    state::writeline(text);
}
