//! Waiting until file descriptors can be read or written: `poll`, `ppoll`, `select` and
//! `pselect6`. A program that reads from more than one place (the keyboard and a pipe, say)
//! asks which of them has something, and sleeps until one does or the time is up. `select`
//! with no fds at all is an old way to sleep for less than a second.
//!
//! What counts as ready:
//!
//! - the terminal: writing, always; reading, once a key was typed and not read yet (in
//!   canonical mode the `read` then waits for the rest of the line, see `terminal::has_input`)
//! - a file: always, both ways, as on Linux
//! - a pipe's read end: when it holds bytes, or when no writer is left (`read` then gives 0,
//!   the end; `poll` also says POLLHUP)
//! - a pipe's write end: when it has room, or when no reader is left (`write` would fail;
//!   `poll` says POLLERR)
//!
//! The fds are looked at once per timer tick until one is ready or the time is up; the program
//! sleeps in between, so other tasks run. Nothing interrupts the wait (there are no signals to
//! deliver), and `select` does not change its timeout to the time left, which Linux does but
//! POSIX leaves open.

use alloc::{vec, vec::Vec};
use core::time::Duration;

use crate::{drivers::timer, kernel_core::scheduler};

use super::{
    files, time,
    user::{self, SysResult},
    EBADF, EINVAL,
};

const POLLIN: u16 = 0x1;
const POLLOUT: u16 = 0x4;
const POLLERR: u16 = 0x8;
const POLLHUP: u16 = 0x10;
const POLLNVAL: u16 = 0x20;
/// POLLRDNORM and POLLWRNORM: the same as POLLIN and POLLOUT here.
const POLLRDNORM: u16 = 0x40;
const POLLWRNORM: u16 = 0x100;

/// The most fds one call looks at (Linux's `FD_SETSIZE`).
const MAX_FDS: u64 = 1024;

/// Call `check` until it finds something ready (a count above 0) or `timeout` has passed;
/// `None` waits for as long as it takes.
fn wait(timeout: Option<Duration>, mut check: impl FnMut() -> SysResult<i64>) -> SysResult<i64> {
    // One tick more, as in `time::sleep_for`: the first tick may come at once.
    let deadline = timeout.map(|length| timer::ticks() + time::ticks_for(length) + 1);
    loop {
        let ready = check()?;
        let time_up = match deadline {
            Some(at) => timeout == Some(Duration::ZERO) || timer::ticks() >= at,
            None => false,
        };
        if ready > 0 || time_up {
            return Ok(ready);
        }
        scheduler::sleep(1);
    }
}

// POLL

/// `poll(fds, count, timeout)`: `fds` is an array of `struct pollfd { int fd; short events;
/// short revents; }`. Fills each `revents` and returns how many have one; `timeout` is in
/// milliseconds, below 0 for no limit, 0 to only look. An fd that is not open gets POLLNVAL; a
/// negative fd is skipped. Rust's standard library calls this at start-up to check that fd 0,
/// 1 and 2 are open.
pub fn poll(fds: u64, count: u64, timeout_ms: u64) -> SysResult<i64> {
    let timeout_ms = timeout_ms as i32;
    let timeout = (timeout_ms >= 0).then(|| Duration::from_millis(timeout_ms as u64));
    poll_for(fds, count, timeout)
}

/// `ppoll(fds, count, timeout, sigmask)`: `poll` with a `struct timespec` (NULL: no limit). The
/// signal mask means nothing here.
pub fn ppoll(fds: u64, count: u64, timeout: u64) -> SysResult<i64> {
    let timeout = match timeout {
        0 => None,
        addr => Some(time::read_timespec(addr)?),
    };
    poll_for(fds, count, timeout)
}

fn poll_for(fds: u64, count: u64, timeout: Option<Duration>) -> SysResult<i64> {
    if count > MAX_FDS {
        return Err(EINVAL);
    }
    let entries = user::bytes_mut(fds, count * 8)?;
    let asked: Vec<(i32, u16)> = entries
        .chunks_exact(8)
        .map(|entry| {
            let fd = i32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
            (fd, u16::from_le_bytes([entry[4], entry[5]]))
        })
        .collect();
    let mut answers = vec![0u16; asked.len()];
    let ready = wait(timeout, || {
        for ((fd, events), answer) in asked.iter().zip(answers.iter_mut()) {
            *answer = revents(*fd, *events);
        }
        Ok(answers.iter().filter(|answer| **answer != 0).count() as i64)
    })?;
    for (entry, answer) in entries.chunks_exact_mut(8).zip(answers) {
        entry[6..8].copy_from_slice(&answer.to_le_bytes());
    }
    Ok(ready)
}

/// The `revents` of one `pollfd`. POLLERR, POLLHUP and POLLNVAL come whether asked or not.
fn revents(fd: i32, events: u16) -> u16 {
    if fd < 0 {
        return 0;
    }
    let Ok(now) = files::readiness(fd as u64) else {
        return POLLNVAL;
    };
    let mut out = 0;
    if now.read {
        out |= events & (POLLIN | POLLRDNORM);
    }
    if now.write {
        out |= events & (POLLOUT | POLLWRNORM);
    }
    if now.hung_up {
        out |= POLLHUP;
    }
    if now.broken {
        out |= POLLERR;
    }
    out
}

// SELECT

/// `select(nfds, readfds, writefds, exceptfds, timeout)`: the sets are bit arrays (`fd_set`)
/// of fds 0 to `nfds - 1`; on return each holds only the fds that are ready that way, and the
/// result is how many bits are left in all three. `timeout` is a `struct timeval` (NULL: no
/// limit). Nothing here has exceptional conditions (out-of-band data), so `exceptfds` comes
/// back empty. An fd in a set that is not open is EBADF.
pub fn select(
    nfds: u64,
    readfds: u64,
    writefds: u64,
    exceptfds: u64,
    timeout: u64,
) -> SysResult<i64> {
    let timeout = match timeout {
        0 => None,
        addr => Some(time::read_timeval(addr)?),
    };
    select_for(nfds, [readfds, writefds, exceptfds], timeout)
}

/// `pselect6(nfds, readfds, writefds, exceptfds, timeout, sigmask)`: `select` with a `struct
/// timespec`. The signal mask means nothing here.
pub fn pselect6(
    nfds: u64,
    readfds: u64,
    writefds: u64,
    exceptfds: u64,
    timeout: u64,
) -> SysResult<i64> {
    let timeout = match timeout {
        0 => None,
        addr => Some(time::read_timespec(addr)?),
    };
    select_for(nfds, [readfds, writefds, exceptfds], timeout)
}

fn select_for(nfds: u64, sets: [u64; 3], timeout: Option<Duration>) -> SysResult<i64> {
    if nfds > MAX_FDS {
        return Err(EINVAL);
    }
    // An fd_set is read and written in whole 64-bit words, as Linux does.
    let words = nfds.div_ceil(64) as usize;
    let asked: Vec<Vec<u64>> = sets
        .iter()
        .map(|&addr| read_set(addr, words))
        .collect::<SysResult<_>>()?;
    for fd in 0..nfds {
        let in_any = asked.iter().any(|set| has(set, fd));
        if in_any && files::readiness(fd).is_err() {
            return Err(EBADF);
        }
    }
    let mut answers = vec![vec![0u64; words]; 3];
    let ready = wait(timeout, || {
        let mut count = 0;
        for answer in answers.iter_mut() {
            answer.fill(0);
        }
        for fd in 0..nfds {
            let wants_read = has(&asked[0], fd);
            let wants_write = has(&asked[1], fd);
            if !wants_read && !wants_write {
                continue;
            }
            let now = files::readiness(fd).map_err(|_| EBADF)?;
            for (set, ready) in [(0, wants_read && now.read), (1, wants_write && now.write)] {
                if ready {
                    answers[set][(fd / 64) as usize] |= 1 << (fd % 64);
                    count += 1;
                }
            }
        }
        Ok(count)
    })?;
    for (addr, answer) in sets.iter().zip(&answers) {
        if *addr != 0 {
            let out = user::bytes_mut(*addr, words as u64 * 8)?;
            for (chunk, word) in out.chunks_exact_mut(8).zip(answer) {
                chunk.copy_from_slice(&word.to_le_bytes());
            }
        }
    }
    Ok(ready)
}

/// The first `words` words of the `fd_set` at `addr`; a NULL set is empty.
fn read_set(addr: u64, words: usize) -> SysResult<Vec<u64>> {
    if addr == 0 {
        return Ok(vec![0; words]);
    }
    let bytes = user::bytes(addr, words as u64 * 8)?;
    Ok(bytes
        .chunks_exact(8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().unwrap_or_default()))
        .collect())
}

fn has(set: &[u64], fd: u64) -> bool {
    set[(fd / 64) as usize] & (1 << (fd % 64)) != 0
}
