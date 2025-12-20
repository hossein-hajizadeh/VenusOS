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
