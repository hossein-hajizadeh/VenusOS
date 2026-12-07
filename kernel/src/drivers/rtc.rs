//! The real-time clock: the battery-backed clock in the CMOS chip that keeps the date and time
//! while the computer is off.
//!
//! It is read once at boot. From then on the time is that reading plus the time since boot
//! (from the timer tick), so reading the clock later is free and never goes backwards.
//!
//! The CMOS chip is reached through two I/O ports: write a register number to 0x70, then read
//! its value from 0x71. The registers used here:
//!
//! | register | holds            |
//! |----------|------------------|
//! | 0x00     | seconds          |
//! | 0x02     | minutes          |
//! | 0x04     | hours            |
//! | 0x07     | day of the month |
//! | 0x08     | month            |
//! | 0x09     | year (two digits)|
//! | 0x0A     | status A: bit 7 set while the clock is updating its registers |
//! | 0x0B     | status B: bit 2 set = binary numbers (else BCD), bit 1 set = 24-hour clock |
//!
//! The clock is taken to be in UTC, as on Linux. Virtual machines may set it to the host's
//! local time instead; then the time is shifted by the time zone.

use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use x86_64::instructions::{interrupts, port::Port};

use crate::{drivers::timer, trace_info};

const CMOS_SELECT: u16 = 0x70;
const CMOS_DATA: u16 = 0x71;
/// Bit 7 of the select port switches off the non-maskable interrupt; keep it off while reading.
const NMI_OFF: u8 = 0x80;

const REG_SECONDS: u8 = 0x00;
const REG_MINUTES: u8 = 0x02;
const REG_HOURS: u8 = 0x04;
const REG_DAY: u8 = 0x07;
const REG_MONTH: u8 = 0x08;
const REG_YEAR: u8 = 0x09;
const REG_STATUS_A: u8 = 0x0A;
const REG_STATUS_B: u8 = 0x0B;

const UPDATE_IN_PROGRESS: u8 = 0x80;
const BINARY_MODE: u8 = 0x04;
const HOURS_24: u8 = 0x02;
/// In 12-hour mode, bit 7 of the hours register means PM.
const HOUR_PM: u8 = 0x80;

/// Seconds since 1970-01-01 00:00 UTC at the moment the timer started counting (boot).
static BOOT_UNIX_SECONDS: AtomicU64 = AtomicU64::new(0);

/// A date and time as the clock keeps it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DateTime {
    year: u64,
    month: u64,
    day: u64,
    hour: u64,
    minute: u64,
    second: u64,
}

/// Read the clock and remember the time of boot. Called once, after the timer is running.
pub fn init() {
    let now = interrupts::without_interrupts(read_stable);
    let unix = unix_seconds(&now);
    let since_boot = timer::monotonic_time().as_secs();
    BOOT_UNIX_SECONDS.store(unix.saturating_sub(since_boot), Ordering::Relaxed);
    trace_info!(
        "[RTC] {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        now.year,
        now.month,
        now.day,
        now.hour,
        now.minute,
        now.second
    );
}

/// The time now, since 1970-01-01 00:00 UTC (the Unix epoch).
pub fn now() -> Duration {
    Duration::from_secs(BOOT_UNIX_SECONDS.load(Ordering::Relaxed)) + timer::monotonic_time()
}

/// Read the clock twice in a row until both readings agree, so a value is not caught halfway
/// through an update (say 09:59:59 turning into 10:00:00).
fn read_stable() -> DateTime {
    let mut last = read_once();
    loop {
        let next = read_once();
        if next == last {
            return next;
        }
        last = next;
    }
}

fn read_once() -> DateTime {
    while read_register(REG_STATUS_A) & UPDATE_IN_PROGRESS != 0 {
        core::hint::spin_loop();
    }
    let status_b = read_register(REG_STATUS_B);
    let binary = status_b & BINARY_MODE != 0;
    let number = |value: u8| -> u64 {
        if binary {
            value as u64
        } else {
            // BCD: 0x59 means 59.
            (value >> 4) as u64 * 10 + (value & 0x0F) as u64
        }
    };

    let raw_hour = read_register(REG_HOURS);
    let mut hour = number(raw_hour & !HOUR_PM);
    if status_b & HOURS_24 == 0 {
        // 12-hour clock: 12 AM is 0, 12 PM is 12.
        hour %= 12;
        if raw_hour & HOUR_PM != 0 {
            hour += 12;
        }
    }

    DateTime {
        // Two digits only; this kernel was written after 2000.
        year: 2000 + number(read_register(REG_YEAR)),
        month: number(read_register(REG_MONTH)),
        day: number(read_register(REG_DAY)),
        hour,
        minute: number(read_register(REG_MINUTES)),
        second: number(read_register(REG_SECONDS)),
    }
}

fn read_register(register: u8) -> u8 {
    let mut select: Port<u8> = Port::new(CMOS_SELECT);
    let mut data: Port<u8> = Port::new(CMOS_DATA);
    unsafe {
        select.write(NMI_OFF | register);
        data.read()
    }
}

/// Seconds since the Unix epoch. Days are counted with the usual formula for the Gregorian
/// calendar, taking March as the first month so that the leap day falls at the end of the year.
fn unix_seconds(t: &DateTime) -> u64 {
    let (year, month) = if t.month <= 2 {
        (t.year - 1, t.month + 9)
    } else {
        (t.year, t.month - 3)
    };
    let era = year / 400;
    let year_of_era = year % 400;
    let day_of_year = (153 * month + 2) / 5 + t.day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    // 719 468 days from 0000-03-01 to 1970-01-01.
    let days = era * 146_097 + day_of_era - 719_468;
    days * 86_400 + t.hour * 3600 + t.minute * 60 + t.second
}
