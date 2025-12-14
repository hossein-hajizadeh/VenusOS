use crate::{kernel_core::scheduler, services::console::ConsoleClient};
use core::str;

pub fn status_thread() {
    const ROW: usize = 0;
    const LABEL: &str = "ticks: ";
    const STATUS_WIDTH: usize = 20;
    const STATUS_COL_START: usize = 60; // Start from column 60 instead of 80
    const STATUS_CLEAR: &str = "                    ";

    let console = ConsoleClient::connect().expect("console service not initialized");
    let mut counter: u64 = 0;
    loop {
        // Clear the status area
        console.write_str_at(ROW, STATUS_COL_START, STATUS_CLEAR);

        // Convert counter to string
        let mut buffer = [0u8; 20];
        let digits = to_decimal(counter, &mut buffer);

        if let Ok(text) = str::from_utf8(&buffer[..digits]) {
            // Write the status in the correct position
            console.write_str_at(ROW, STATUS_COL_START, LABEL);
            console.write_str_at(ROW, STATUS_COL_START + LABEL.len(), text);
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
