mod client;
mod input;
mod service;
mod state;

pub use client::ConsoleClient;
pub use input::{push_history, push_input_char};
pub use service::init;

pub fn client() -> Option<ConsoleClient> {
    ConsoleClient::connect().ok()
}
