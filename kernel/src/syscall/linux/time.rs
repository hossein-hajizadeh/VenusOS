//! Time for C programs: the clocks, and sleeping.
//!
//! There are two kinds of clock. The real-time clock (`CLOCK_REALTIME`, also behind `time()`
//! and `gettimeofday()`) is the date and time, read from the CMOS clock at boot (see
//! `drivers::rtc`). Every other clock counts from boot and never jumps, which is what a program
//! wants for measuring how long something took. Both move in steps of the 10 ms timer tick.
//!
//! Sleeping blocks the program in the scheduler: other tasks run, and the timer tick makes it
//! ready again when the time is up.

use core::time::Duration;

use crate::{
    drivers::{rtc, timer},
    process, scheduler,
};

use super::{user, user::SysResult, EINVAL};

const CLOCK_REALTIME: u64 = 0;
const CLOCK_REALTIME_COARSE: u64 = 5;
const CLOCK_TAI: u64 = 11;

/// `clock_nanosleep`: the time given is a moment on the clock, not a length.
const TIMER_ABSTIME: u64 = 1;

const NANOS_PER_TICK: u128 = timer::TICK_MS as u128 * 1_000_000;

fn now(clock: u64) -> Duration {
    match clock {
        CLOCK_REALTIME | CLOCK_REALTIME_COARSE | CLOCK_TAI => rtc::now(),
        _ => timer::monotonic_time(),
    }
}

/// `clock_gettime(clock, timespec)`.
pub fn clock_gettime(clock: u64, timespec: u64) -> SysResult<i64> {
    write_pair(timespec, now(clock), 1)
}

/// `clock_getres(clock, timespec)`: how fine the clock is, one timer tick.
pub fn clock_getres(timespec: u64) -> SysResult<i64> {
    if timespec != 0 {
        write_pair(timespec, Duration::from_millis(timer::TICK_MS as u64), 1)?;
    }
    Ok(0)
}

/// `gettimeofday(timeval, timezone)`: the date and time in seconds and microseconds. The time
/// zone, an old field, is always UTC.
pub fn gettimeofday(timeval: u64, timezone: u64) -> SysResult<i64> {
    if timeval != 0 {
        write_pair(timeval, rtc::now(), 1000)?;
    }
    if timezone != 0 {
        user::bytes_mut(timezone, 8)?.fill(0);
    }
    Ok(0)
}

/// `time(where)`: seconds since 1970, also stored at `where` if it is not 0.
pub fn time(at: u64) -> SysResult<i64> {
    let seconds = rtc::now().as_secs();
    if at != 0 {
        user::bytes_mut(at, 8)?.copy_from_slice(&seconds.to_le_bytes());
    }
    Ok(seconds as i64)
}

/// `times(buffer)`: the clock ticks (100 a second) since boot, which programs subtract to time
/// something. The first field of `struct tms` is the CPU time of the process, the time in the
/// kernel included; the time of its children is not counted.
pub fn times(buffer: u64) -> SysResult<i64> {
    if buffer != 0 {
        let out = user::bytes_mut(buffer, 32)?;
        out.fill(0);
        out[..8].copy_from_slice(&cpu_ticks().to_le_bytes());
    }
    Ok((timer::monotonic_time().as_millis() / 10) as i64)
}

/// The CPU time of the current process.
fn cpu_ticks() -> u64 {
    process::get_current_pid()
        .and_then(scheduler::usage)
        .map_or(0, |(ticks, _)| ticks)
}

/// `getrusage(who, usage)`: the CPU time the process used. Everything else is 0, which
/// programs read as "too little to measure", and so is the time of its children (`who` -1).
pub fn getrusage(who: u64, usage: u64) -> SysResult<i64> {
    user::bytes_mut(usage, 144)?.fill(0);
    if who as i32 == 0 {
        let time = Duration::from_millis(cpu_ticks() * timer::TICK_MS as u64);
        write_pair(usage, time, 1000)?;
    }
    Ok(0)
}

/// `nanosleep(length, remaining)`: what `sleep` and `usleep` call. Nothing interrupts a sleep
/// here, so `remaining` is never needed.
pub fn nanosleep(length: u64) -> SysResult<i64> {
    sleep_for(read_timespec(length)?);
    Ok(0)
}

/// `clock_nanosleep(clock, flags, time, remaining)`: glibc's `sleep` calls this one.
pub fn clock_nanosleep(clock: u64, flags: u64, time: u64) -> SysResult<i64> {
    let time = read_timespec(time)?;
    let length = if flags & TIMER_ABSTIME != 0 {
        time.saturating_sub(now(clock))
    } else {
        time
    };
    sleep_for(length);
    Ok(0)
}

/// Sleep at least `length`. The scheduler wakes a task on a tick, so the count is rounded up and
/// one tick added: the first tick may come at once.
fn sleep_for(length: Duration) {
    let ticks = ticks_for(length);
    if ticks == 0 {
        scheduler::yield_now();
    } else {
        scheduler::sleep(ticks + 1);
    }
}

/// How many timer ticks `length` is, rounded up.
pub(super) fn ticks_for(length: Duration) -> u64 {
    length.as_nanos().div_ceil(NANOS_PER_TICK) as u64
}

/// Read a `struct timespec { long tv_sec; long tv_nsec; }`.
pub(super) fn read_timespec(addr: u64) -> SysResult<Duration> {
    read_pair(addr, 1)
}

/// Read a `struct timeval { long tv_sec; long tv_usec; }`.
pub(super) fn read_timeval(addr: u64) -> SysResult<Duration> {
    read_pair(addr, 1000)
}

/// Read a time written as two 8-byte numbers: seconds, then the rest in units of
/// `nanos_per_unit` nanoseconds (as `write_pair` writes it).
fn read_pair(addr: u64, nanos_per_unit: u32) -> SysResult<Duration> {
    let bytes = user::bytes(addr, 16)?;
    let seconds = i64::from_le_bytes(bytes[..8].try_into().unwrap_or_default());
    let units = i64::from_le_bytes(bytes[8..].try_into().unwrap_or_default());
    let units_per_second = (1_000_000_000 / nanos_per_unit) as i64;
    if seconds < 0 || !(0..units_per_second).contains(&units) {
        return Err(EINVAL);
    }
    Ok(Duration::new(seconds as u64, units as u32 * nanos_per_unit))
}

/// Write a time as two 8-byte numbers: seconds, then the rest in units of `nanos_per_unit`
/// nanoseconds (1 for `timespec`, 1000 for `timeval`).
fn write_pair(addr: u64, time: Duration, nanos_per_unit: u32) -> SysResult<i64> {
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&time.as_secs().to_le_bytes());
    out[8..].copy_from_slice(&((time.subsec_nanos() / nanos_per_unit) as u64).to_le_bytes());
    user::bytes_mut(addr, 16)?.copy_from_slice(&out);
    Ok(0)
}
