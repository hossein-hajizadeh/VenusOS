//! The rest of what a C library asks the kernel, mostly while it starts: the system's name,
//! random bytes, limits, locks between threads and signals.
//!
//! glibc (used by the C++ programs) asks for much more of this than musl. A VenusOS process
//! has one thread and there are no signals, so most answers are short: a lock (futex) never
//! has anyone to wake, a signal handler can be set but no signal ever comes. Where a call
//! would need something VenusOS does not have, it says so with an error, as Linux would.

use crate::{
    kernel_core::process::{self, DEFAULT_USER_STACK_SIZE},
    trace_info, trace_warn,
};

use super::{user, user::SysResult, EAGAIN, EINVAL, ENOENT, ENOSYS, EPERM, ESRCH};

/// `uname(buffer)`: the name of the system, as `uname -a` prints it. `struct utsname` is six
/// strings of 65 bytes: system, computer, release, version, machine, domain.
pub fn uname(buffer: u64) -> SysResult<i64> {
    const FIELD: usize = 65;
    let fields = [
        "VenusOS",
        "venus",
        env!("CARGO_PKG_VERSION"),
        "VenusOS kernel, written in Rust",
        "x86_64",
        "(none)",
    ];
    let mut out = [0u8; FIELD * 6];
    for (i, field) in fields.iter().enumerate() {
        let len = field.len().min(FIELD - 1);
        out[i * FIELD..i * FIELD + len].copy_from_slice(&field.as_bytes()[..len]);
    }
    user::bytes_mut(buffer, out.len() as u64)?.copy_from_slice(&out);
    Ok(0)
}

/// `getrandom(buf, length, flags)`: bytes from the CPU's time-stamp counter, mixed. They differ
/// from run to run but are not secret: fine for hash tables, not for keys.
pub fn getrandom(buf: u64, length: u64) -> SysResult<i64> {
    let out = user::bytes_mut(buf, length.min(256))?;
    let mut state = unsafe { core::arch::x86_64::_rdtsc() } | 1;
    for byte in out.iter_mut() {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state >> 32) as u8;
    }
    Ok(out.len() as i64)
}

/// `prlimit64(pid, resource, new, old)`: the limits of the process. They can be read, not
/// changed.
pub fn prlimit64(resource: u64, new_limit: u64, old_limit: u64) -> SysResult<i64> {
    const RLIMIT_STACK: u64 = 3;
    const RLIMIT_NOFILE: u64 = 7;
    const RLIM_INFINITY: u64 = u64::MAX;
    if new_limit != 0 {
        return Err(EPERM);
    }
    if old_limit != 0 {
        let limit = match resource {
            RLIMIT_STACK => DEFAULT_USER_STACK_SIZE,
            RLIMIT_NOFILE => super::files::MAX_FDS,
            _ => RLIM_INFINITY,
        };
        let mut out = [0u8; 16]; // struct rlimit { rlim_cur; rlim_max; }
        out[..8].copy_from_slice(&limit.to_le_bytes());
        out[8..].copy_from_slice(&limit.to_le_bytes());
        user::bytes_mut(old_limit, 16)?.copy_from_slice(&out);
    }
    Ok(0)
}

/// `futex(addr, op, value, ...)`: the kernel half of a lock between threads. A thread that
/// finds the lock taken sleeps with FUTEX_WAIT; the one that releases it wakes it with
/// FUTEX_WAKE. With one thread per process nobody ever sleeps, so WAKE has nothing to do, and a
/// WAIT can only be a lock that is already free again (EAGAIN: try again).
pub fn futex(addr: u64, op: u64, value: u64) -> SysResult<i64> {
    const FUTEX_WAIT: u64 = 0;
    const FUTEX_WAKE: u64 = 1;
    const FUTEX_WAIT_BITSET: u64 = 9;
    const FUTEX_WAKE_BITSET: u64 = 10;
    const FUTEX_CMD_MASK: u64 = 0x7F; // without FUTEX_PRIVATE_FLAG and FUTEX_CLOCK_REALTIME
    match op & FUTEX_CMD_MASK {
        FUTEX_WAKE | FUTEX_WAKE_BITSET => Ok(0), // woke nobody
        FUTEX_WAIT | FUTEX_WAIT_BITSET => {
            let bytes = user::bytes(addr, 4)?;
            let current = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if current != value as u32 {
                return Err(EAGAIN);
            }
            // Only another thread could change the value: the program would wait forever.
            trace_warn!("[LINUX] futex wait with no other thread to wake it");
            Err(ENOSYS)
        }
        _ => Err(ENOSYS),
    }
}

/// `rt_sigaction(signal, new, old, size)`: set a signal handler. Accepted, but no signal ever
/// comes: VenusOS has none yet.
pub fn rt_sigaction(old_action: u64) -> SysResult<i64> {
    if old_action != 0 {
        user::bytes_mut(old_action, 32)?.fill(0); // no handler before either
    }
    Ok(0)
}

/// `rt_sigprocmask(how, set, old, size)`: block or unblock signals. Nothing to block.
pub fn rt_sigprocmask(old_set: u64) -> SysResult<i64> {
    if old_set != 0 {
        user::bytes_mut(old_set, 8)?.fill(0);
    }
    Ok(0)
}

/// `sigaltstack(new, old)`: a separate stack for signal handlers (Rust's standard library
/// sets one up to report stack overflows). Accepted; the old one is "none" (SS_DISABLE).
pub fn sigaltstack(old_stack: u64) -> SysResult<i64> {
    const SS_DISABLE: u32 = 2;
    if old_stack != 0 {
        // stack_t { void *ss_sp; int ss_flags; size_t ss_size; }
        let stack = user::bytes_mut(old_stack, 24)?;
        stack.fill(0);
        stack[8..12].copy_from_slice(&SS_DISABLE.to_le_bytes());
    }
    Ok(0)
}

/// `kill`, `tkill` and `tgkill`: send a signal. A program can only signal itself, and a signal
/// ends it, as most signals do by default on Linux: the exit code is 128 + the signal number
/// (`abort()` sends SIGABRT, 6, so 134). Signal 0 only asks whether the process exists.
pub fn kill(target: u64, signal: u64) -> SysResult<i64> {
    let me = process::get_current_pid().unwrap_or(0) as u64;
    if target != me && target != 0 {
        return Err(ESRCH);
    }
    if signal == 0 {
        return Ok(0);
    }
    if signal >= 64 {
        return Err(EINVAL);
    }
    trace_info!("[LINUX] signal {} to itself: ending the program", signal);
    process::process_exit(128 + signal as i32)
}

/// `readlink` and `readlinkat`: VenusOS has no symbolic links, and no /proc (glibc asks for
/// /proc/self/exe).
pub fn readlink(path: u64) -> SysResult<i64> {
    if user::path(path)?.starts_with("/proc/") {
        Err(ENOENT)
    } else {
        Err(EINVAL) // not a link
    }
}
