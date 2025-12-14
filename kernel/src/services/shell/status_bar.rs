use crate::{kernel_core::scheduler, services::console::ConsoleClient};
use core::str;

pub fn status_thread() {
    const ROW: usize = 0;
    const LABEL: &str = "status ticks: ";
    const STATUS_WIDTH: usize = 40;
    const STATUS_COL_START: usize = 80 - STATUS_WIDTH;
    const STATUS_CLEAR: &str = "                                        ";

    let console = ConsoleClient::connect().expect("console service not initialized");
    let mut counter: u64 = 0;
    loop {
        console.write_str_at(ROW, STATUS_COL_START, STATUS_CLEAR);
        let mut buffer = [0u8; 20];
        let digits = to_decimal(counter, &mut buffer);
        let total = LABEL.len() + digits;
        let offset = STATUS_WIDTH.saturating_sub(total);
        let col = STATUS_COL_START + offset;
        if let Ok(text) = str::from_utf8(&buffer[..digits]) {
            console.write_str_at(ROW, col, LABEL);
            console.write_str_at(ROW, col + LABEL.len(), text);
        }
        counter = counter.wrapping_add(1);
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
