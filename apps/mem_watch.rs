use core::str;

use crate::{kernel_core::memory::mem, services::console::ConsoleClient, trace_info, trace_warn};

pub fn run() {
    trace_info!("[DEMO] mem_watch invoked");
    let console = match ConsoleClient::connect() {
        Ok(client) => client,
        Err(err) => {
            trace_warn!("[DEMO] console unavailable for mem_watch: {:?}", err);
            return;
        }
    };
    let frames = mem::remaining_frames();
    let kib = frames.saturating_mul(4096) / 1024;
    let mut scratch = [0u8; 32];
    console.writeline("[mem_watch] Hello from user app!");
    console.write("[mem_watch] free frames : ");
    write_number(&console, frames, &mut scratch);
    console.writeline("");
    console.write("[mem_watch] approx free : ");
    write_number(&console, kib, &mut scratch);
    console.writeline(" KiB");
    console.writeline("[mem_watch] Done. Call again any time.");
}

fn write_number(console: &ConsoleClient, value: u64, scratch: &mut [u8; 32]) {
    let digits = to_decimal(value, scratch);
    if let Ok(text) = str::from_utf8(&scratch[..digits]) {
        console.write(text);
    } else {
        console.write("?");
    }
}

fn to_decimal(mut value: u64, out: &mut [u8; 32]) -> usize {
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
