use crate::{kernel_core::scheduler, services::console::ConsoleClient};
use core::str;

/// The "ticks: N" counter in the top right corner. Switched off for now; set this to `true`
/// to show it again.
pub const ENABLED: bool = false;

#[allow(dead_code)] // only spawned when ENABLED is true
pub fn status_thread() {
    const ROW: usize = 0;
    const LABEL: &str = "ticks: ";
    const STATUS_COL_START: usize = 60; // Start from column 60 instead of 80
    const STATUS_WIDTH: usize = 20;

    let console = ConsoleClient::connect().expect("console service not initialized");
    let mut counter: u64 = 0;
    loop {
        // "ticks: N" padded with spaces to the full width and written in one go. Blanking the
        // area first and then writing made it flicker, since this runs on every timer tick.
        let mut line = [b' '; STATUS_WIDTH];
        line[..LABEL.len()].copy_from_slice(LABEL.as_bytes());
        let mut buffer = [0u8; 20];
        let digits = to_decimal(counter, &mut buffer).min(STATUS_WIDTH - LABEL.len());
        line[LABEL.len()..LABEL.len() + digits].copy_from_slice(&buffer[..digits]);

        if let Ok(text) = str::from_utf8(&line) {
            console.write_str_at(ROW, STATUS_COL_START, text);
        }
        counter = counter.wrapping_add(1);

        // Yield to allow other tasks to run
        scheduler::yield_now();
    }
}

fn to_decimal(mut value: u64, out: &mut [u8; 20]) -> usize {
    if value == 0 {
        out[0] = b'0';
        return 1;
    }

    let mut len = 0;
    while value > 0 {
        out[len] = b'0' + (value % 10) as u8;
        value /= 10;
        len += 1;
    }

    for i in 0..len / 2 {
        out.swap(i, len - 1 - i);
    }

    len
}
