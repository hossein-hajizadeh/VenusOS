use core::{
    str,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::services::console;

static TICKS: AtomicU64 = AtomicU64::new(0);

pub fn init() {}
pub fn schedule() {}

pub fn tick() {
    let count = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    display_tick_count(count);
}

fn display_tick_count(count: u64) {
    const ROW: usize = 1;
    const LABEL: &str = "Timer ticks: ";

    let Some(console) = console::client() else {
        return;
    };

    console.clear_row(ROW);
    console.write_str_at(ROW, 0, LABEL);
    let mut tmp = [0u8; 20];
    let digits = to_decimal(count, &mut tmp);
    if let Ok(text) = str::from_utf8(&tmp[..digits]) {
        console.write_str_at(ROW, LABEL.len(), text);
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
