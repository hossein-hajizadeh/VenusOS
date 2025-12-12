use core::str;

use crate::{
    libs::syscall::{console, fs},
    trace_info,
};

pub fn run() {
    trace_info!("[DEMO] syscall_demo invoked");
    let _ = console::clear();
    let _ = console::write_line("[syscall_demo] INT 0x80 demo running");
    let _ = console::write("[syscall_demo] this line uses opcode 1");
    let _ = console::write_line("");
    match console::write_line("[syscall_demo] finishing up...") {
        Ok(_) => {
            let _ = console::write_line("[syscall_demo] done!");
        }
        Err(err) => {
            trace_info!("[DEMO] write failed with code {:?}", err);
        }
    }

    let fname = "sys_demo.txt";
    let body = "venusfs via syscall!";
    match fs::write(fname, body.as_bytes()) {
        Ok(len) => {
            let _ = console::write_line("[syscall_demo] fs_write ok");
            let mut buffer = [0u8; 64];
            match fs::read(fname, &mut buffer) {
                Ok(read_len) => {
                    let msg = match str::from_utf8(&buffer[..read_len]) {
                        Ok(text) => text,
                        Err(_) => "<binary data>",
                    };
                    let _ = console::write_line("[syscall_demo] read back:");
                    let _ = console::write_line(msg);
                }
                Err(err) => {
                    trace_info!("[DEMO] fs_read failed {:?}", err);
                }
            }
            trace_info!("[DEMO] wrote {} bytes via syscall", len);
        }
        Err(err) => trace_info!("[DEMO] fs_write failed with code {:?}", err),
    }
    let _ = fs::delete(fname);
}
