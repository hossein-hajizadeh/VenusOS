use super::raw;

const SYSCALL_PROCESS_EXIT: u64 = 20;
const SYSCALL_PROCESS_SPAWN: u64 = 22;
const SYSCALL_PROCESS_WAIT: u64 = 23;

/// Why a program could not be started or waited for: the negative error number the kernel
/// returned (-2 not found, -8 not a program, -10 not a child, -12 out of memory).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub i64);

pub fn exit(exit_code: i32) -> ! {
    let _ = raw::invoke(SYSCALL_PROCESS_EXIT, exit_code as u64, 0, 0, 0, 0, 0);
    wait_forever()
}

/// Start a program, found like in the shell (`fib`, `c_hello`, or a path), with `arguments`
/// separated by spaces. It runs at the same time as this one; returns its process id.
pub fn spawn(program: &str, arguments: &str) -> Result<u32, Error> {
    let ret = raw::invoke(
        SYSCALL_PROCESS_SPAWN,
        program.as_ptr() as u64,
        program.len() as u64,
        arguments.as_ptr() as u64,
        arguments.len() as u64,
        0,
        0,
    );
    if ret < 0 {
        Err(Error(ret))
    } else {
        Ok(ret as u32)
    }
}

/// Wait until the program `pid` (one this program started) ends; returns its exit code.
pub fn wait(pid: u32) -> Result<u8, Error> {
    let ret = raw::invoke(SYSCALL_PROCESS_WAIT, pid as u64, 0, 0, 0, 0, 0);
    if ret < 0 {
        Err(Error(ret))
    } else {
        Ok(ret as u8)
    }
}

fn wait_forever() -> ! {
    loop {
        core::hint::spin_loop();
    }
}
