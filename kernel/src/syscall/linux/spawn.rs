//! Starting another program and waiting for it: what a shell or a menu needs.
//!
//! Linux does this with `fork` (copy the whole process) and then `execve` (replace the copy
//! with the new program); musl's `posix_spawn` uses `clone` with a shared address space plus
//! `execve` and a pipe. VenusOS has one call that does it all instead:
//!
//! ```text
//! pid = syscall(1000, path, argv, envp, fds)    start `path` with these arguments and environment
//! ```
//!
//! The new program starts in the caller's current folder and runs at the same time as the
//! caller. `fds` is an array of three ints: the caller's fds that become the new program's fd
//! 0, 1 and 2, -1 for one that starts closed. With `fds` NULL it gets the caller's own fd 0, 1
//! and 2 (the terminal, or the files and pipes the shell gave it). No other fd is passed on.
//!
//! `userland/libc/posix_spawn.c` builds the standard `posix_spawn` and `posix_spawnp` on it, so
//! ordinary C code works unchanged. It works through the file actions (`dup2`, `close`, `open`)
//! itself and passes the result here as `fds`: a program can start another with a pipe as its
//! input or output.
//!
//! `wait4` (C's `wait` and `waitpid`) waits for a child to end and gives its exit status. The
//! status word is the one Linux uses for a normal exit: the code in bits 8-15, so the C macros
//! `WIFEXITED` and `WEXITSTATUS` work.

use alloc::{string::String, vec::Vec};

use crate::{fs, process, trace_info};

use super::{
    files::{self, AT_FDCWD},
    user::{self, SysResult},
    EAGAIN, ECHILD, EINVAL, ENOEXEC, ENOMEM,
};

/// VenusOS's own call number; Linux numbers stop below 500.
pub const SYS_VENUS_SPAWN: u64 = 1000;

/// `wait4` option: do not wait, return 0 if the child is still running.
const WNOHANG: u64 = 1;

/// The most arguments or environment strings one call takes.
const MAX_STRINGS: usize = 256;

/// `spawn(path, argv, envp, fds)`: start a program; returns its process id.
pub fn spawn(path: u64, argv: u64, envp: u64, fds: u64) -> SysResult<i64> {
    let path = files::path_at(AT_FDCWD, user::path(path)?)?;
    let args = strings(argv)?;
    let env = strings(envp)?;
    let image = fs::read_file(&path).map_err(files::errno)?;
    let cwd = process::files::cwd();

    let mut arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    if arg_refs.is_empty() {
        arg_refs.push(fs::file_name(&path));
    }
    let env_refs: Vec<&str> = env.iter().map(String::as_str).collect();
    let stdio = Some(process::files::stdio_of(stdio_fds(fds)?)?);
    let (handle, _task) = process::spawn_user_process_with_stdio(
        &image, &arg_refs, &env_refs, &cwd, stdio,
    )
    .map_err(|err| match err {
        process::ProcessError::InvalidImage => ENOEXEC,
        process::ProcessError::FrameExhausted => ENOMEM,
        _ => EAGAIN,
    })?;
    trace_info!("[LINUX] spawn {} as pid {}", path, handle.id().raw());
    Ok(handle.id().raw() as i64)
}

/// `wait4(pid, status, options, rusage)`: wait for child `pid` (or any child for -1) to end.
/// Returns the child's id, or 0 with WNOHANG if it is still running.
pub fn wait4(pid: u64, status: u64, options: u64) -> SysResult<i64> {
    let pid = match pid as i64 {
        -1 => None,
        pid if pid > 0 && pid <= u16::MAX as i64 => Some(pid as u16),
        // Process groups (0 and below -1) do not exist here.
        _ => return Err(EINVAL),
    };
    let me = process::get_current_pid().unwrap_or(0);
    let ended = process::wait_child(me, pid, options & WNOHANG == 0)
        .map_err(|process::WaitError::NoChild| ECHILD)?;
    let Some((child, code)) = ended else {
        return Ok(0);
    };
    if status != 0 {
        let word = ((code as u32) & 0xFF) << 8;
        user::bytes_mut(status, 4)?.copy_from_slice(&word.to_le_bytes());
    }
    Ok(child as i64)
}

/// The caller's fds for the new program's fd 0, 1 and 2: the `int[3]` at `fds`, or 0, 1 and 2
/// if it is NULL. A negative one means closed.
fn stdio_fds(fds: u64) -> SysResult<[Option<u64>; 3]> {
    if fds == 0 {
        return Ok([Some(0), Some(1), Some(2)]);
    }
    let raw = user::bytes(fds, 12)?;
    let mut out = [None; 3];
    for (slot, bytes) in out.iter_mut().zip(raw.chunks_exact(4)) {
        let fd = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        *slot = (fd >= 0).then_some(fd as u64);
    }
    Ok(out)
}

/// A NULL-terminated array of C strings in the program's memory (argv, envp). A NULL array is
/// empty.
fn strings(array: u64) -> SysResult<Vec<String>> {
    let mut out = Vec::new();
    if array == 0 {
        return Ok(out);
    }
    for index in 0..MAX_STRINGS as u64 {
        let raw = user::bytes(array + index * 8, 8)?;
        let pointer = u64::from_le_bytes(raw.try_into().map_err(|_| EINVAL)?);
        if pointer == 0 {
            return Ok(out);
        }
        out.push(user::path(pointer)?);
    }
    Err(EINVAL)
}
