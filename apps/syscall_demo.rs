use core::{arch::asm, str};

use crate::trace_info;

const SYSCALL_WRITE: u64 = 1;
const SYSCALL_WRITE_LINE: u64 = 2;
const SYSCALL_CLEAR: u64 = 3;
const SYSCALL_FS_WRITE: u64 = 10;
const SYSCALL_FS_READ: u64 = 11;
const SYSCALL_FS_DELETE: u64 = 12;

pub fn run() {
    trace_info!("[DEMO] syscall_demo invoked");
    let _ = syscall_clear();
    let _ = syscall_write_line("[syscall_demo] INT 0x80 demo running");
    let _ = syscall_write("[syscall_demo] this line uses opcode 1");
    let _ = syscall_write_line("");
    match syscall_write_line("[syscall_demo] finishing up...") {
        Ok(_) => {
            let _ = syscall_write_line("[syscall_demo] done!");
        }
        Err(err) => {
            trace_info!("[DEMO] write failed with code {}", err);
        }
    }

    let fname = "sys_demo.txt";
    let body = "venusfs via syscall!";
    match syscall_fs_write(fname, body.as_bytes()) {
        Ok(len) => {
            let _ = syscall_write_line("[syscall_demo] fs_write ok");
            let mut buffer = [0u8; 64];
            match syscall_fs_read(fname, &mut buffer) {
                Ok(read_len) => {
                    let msg = match str::from_utf8(&buffer[..read_len]) {
                        Ok(text) => text,
                        Err(_) => "<binary data>",
                    };
                    let _ = syscall_write_line("[syscall_demo] read back:");
                    let _ = syscall_write_line(msg);
                }
                Err(err) => {
                    trace_info!("[DEMO] fs_read failed {}", err);
                }
            }
            trace_info!("[DEMO] wrote {} bytes via syscall", len);
        }
        Err(err) => trace_info!("[DEMO] fs_write failed with code {}", err),
    }
    let _ = syscall_fs_delete(fname);
}

fn syscall_write(text: &str) -> Result<usize, i64> {
    syscall_string(SYSCALL_WRITE, text)
}

fn syscall_write_line(text: &str) -> Result<usize, i64> {
    syscall_string(SYSCALL_WRITE_LINE, text)
}

fn syscall_clear() -> Result<(), i64> {
    syscall_invoke(SYSCALL_CLEAR, 0, 0, 0, 0, 0, 0).map(|_| ())
}

fn syscall_string(number: u64, text: &str) -> Result<usize, i64> {
    let ret = syscall_invoke(number, text.as_ptr() as u64, text.len() as u64, 0, 0, 0, 0)?;
    Ok(ret as usize)
}

fn syscall_fs_write(name: &str, data: &[u8]) -> Result<usize, i64> {
    syscall_invoke(
        SYSCALL_FS_WRITE,
        name.as_ptr() as u64,
        name.len() as u64,
        data.as_ptr() as u64,
        data.len() as u64,
        0,
        0,
    )
    .map(|v| v as usize)
}

fn syscall_fs_read(name: &str, buffer: &mut [u8]) -> Result<usize, i64> {
    syscall_invoke(
        SYSCALL_FS_READ,
        name.as_ptr() as u64,
        name.len() as u64,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
        0,
        0,
    )
    .map(|v| v as usize)
}

fn syscall_fs_delete(name: &str) -> Result<(), i64> {
    syscall_invoke(
        SYSCALL_FS_DELETE,
        name.as_ptr() as u64,
        name.len() as u64,
        0,
        0,
        0,
        0,
    )
    .map(|_| ())
}

fn syscall_invoke(
    number: u64,
    arg0: u64,
    arg1: u64,
    arg2: u64,
    arg3: u64,
    arg4: u64,
    arg5: u64,
) -> Result<u64, i64> {
    let mut result: i64;
    unsafe {
        asm!(
            "push rbx",
            "mov rbx, {arg0}",
            "int 0x80",
            "pop rbx",
            arg0 = in(reg) arg0,
            inlateout("rax") number as i64 => result,
            inlateout("rcx") arg1 => _,
            inlateout("rdx") arg2 => _,
            inlateout("rsi") arg3 => _,
            inlateout("rdi") arg4 => _,
            inlateout("r8") arg5 => _,
            options(preserves_flags)
        );
    }
    if result < 0 {
        Err(result)
    } else {
        Ok(result as u64)
    }
}
