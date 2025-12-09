use core::{
    fmt::{self, Write},
    sync::atomic::{AtomicU8, Ordering},
};

use crate::drivers::serial;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Error = 0,
    Warn = 1,
    Info = 2,
    Debug = 3,
}

impl Level {
    fn as_str(&self) -> &'static str {
        match self {
            Level::Error => "ERR",
            Level::Warn => "WRN",
            Level::Info => "INF",
            Level::Debug => "DBG",
        }
    }
}

static LOG_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

pub fn set_level(level: Level) {
    LOG_LEVEL.store(level as u8, Ordering::Relaxed);
}

fn enabled(level: Level) -> bool {
    level as u8 <= LOG_LEVEL.load(Ordering::Relaxed)
}

pub fn log(level: Level, args: fmt::Arguments<'_>) {
    if !enabled(level) {
        return;
    }

    serial_log(level, args);
}

fn serial_log(level: Level, args: fmt::Arguments<'_>) {
    let mut logger = serial::logger();
    let _ = write!(logger, "[{}] ", level.as_str());
    let _ = logger.write_fmt(args);
    let _ = logger.write_str("\n");
}

#[macro_export]
macro_rules! trace_debug {
    ($($arg:tt)*) => {{
        $crate::libs::trace::log($crate::libs::trace::Level::Debug, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_info {
    ($($arg:tt)*) => {{
        $crate::libs::trace::log($crate::libs::trace::Level::Info, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_warn {
    ($($arg:tt)*) => {{
        $crate::libs::trace::log($crate::libs::trace::Level::Warn, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_error {
    ($($arg:tt)*) => {{
        $crate::libs::trace::log($crate::libs::trace::Level::Error, core::format_args!($($arg)*));
    }};
}
