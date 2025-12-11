use core::arch::asm;

use crate::trace_info;

const SYSCALL_WRITE: u64 = 1;
const SYSCALL_WRITE_LINE: u64 = 2;
const SYSCALL_CLEAR: u64 = 3;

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
