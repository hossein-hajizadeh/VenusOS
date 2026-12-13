use core::{
    cell::UnsafeCell,
    fmt::{self, Write},
    hint::spin_loop,
    str,
    sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
};

use spin::Once;

use crate::drivers::serial;

/// Timer for timestamps - simple counter based implementation
static TIMESTAMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
struct Timestamp {
    value: usize,
}

impl Timestamp {
    fn new() -> Self {
        Self {
            value: TIMESTAMP_COUNTER.fetch_add(1, Ordering::Relaxed),
        }
    }

    fn as_usize(&self) -> usize {
        self.value
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    Error = 0,
    Warn = 1,
    Info = 2,
    Debug = 3,
}

impl Level {
    pub fn as_str(&self) -> &'static str {
        match self {
            Level::Error => "ERR",
            Level::Warn => "WRN",
            Level::Info => "INF",
            Level::Debug => "DBG",
        }
    }

    /// The level named `error`, `warn`, `info` or `debug`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "error" => Some(Level::Error),
            "warn" => Some(Level::Warn),
            "info" => Some(Level::Info),
            "debug" => Some(Level::Debug),
            _ => None,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Level::Error,
            1 => Level::Warn,
            2 => Level::Info,
            _ => Level::Debug,
        }
    }
}

static LOG_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);
static LOG_BUFFER: LogBuffer = LogBuffer::new();
static CONSOLE_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
/// The most detailed level that is also shown on the screen; serial gets everything up to
/// `LOG_LEVEL`. Errors and warnings only, so that starting a program does not fill the
/// screen with the kernel's notes about it (`debug trace console info` shows them again).
static CONSOLE_LEVEL: AtomicU8 = AtomicU8::new(Level::Warn as u8);

/// Simple filter structure for log filtering
struct LogFilter {
    level_filter: Option<Level>,
    pattern: [u8; 64], // Simple string pattern
    pattern_len: u8,
    enabled: bool,
}

impl LogFilter {
    #[allow(dead_code)] // not called yet
    const fn new() -> Self {
        Self {
            level_filter: None,
            pattern: [0; 64],
            pattern_len: 0,
            enabled: false,
        }
    }

    fn set_level_filter(&mut self, level: Option<Level>) {
        self.level_filter = level;
    }

    fn set_pattern(&mut self, pattern: &str) {
        let bytes = pattern.as_bytes();
        let len = bytes.len().min(63);
        self.pattern[..len].copy_from_slice(&bytes[..len]);
        self.pattern_len = len as u8;
        self.enabled = len > 0;
    }

    fn matches(&self, level: Level, message: &str) -> bool {
        if !self.enabled {
            return true;
        }

        if let Some(filter_level) = self.level_filter {
            if (level as u8) < (filter_level as u8) {
                return false;
            }
        }

        if self.pattern_len > 0 {
            let pattern_str =
                str::from_utf8(&self.pattern[..self.pattern_len as usize]).unwrap_or("");
            if !message.contains(pattern_str) {
                return false;
            }
        }

        true
    }
}

static mut GLOBAL_FILTER: LogFilter = LogFilter {
    level_filter: None,
    pattern: [0; 64],
    pattern_len: 0,
    enabled: false,
};

pub fn set_level(level: Level) {
    LOG_LEVEL.store(level as u8, Ordering::Relaxed);
}

/// Shows a log line on the screen.
pub type ScreenSink = fn(Level, &str);

static SCREEN: Once<ScreenSink> = Once::new();

/// The console gives itself here, so that logging does not depend on it.
pub fn set_screen(sink: ScreenSink) {
    SCREEN.call_once(|| sink);
}

pub fn set_console_log_enabled(enabled: bool) {
    CONSOLE_LOG_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn set_console_level(level: Level) {
    CONSOLE_LEVEL.store(level as u8, Ordering::Relaxed);
}

pub fn console_level() -> Level {
    Level::from_u8(CONSOLE_LEVEL.load(Ordering::Relaxed))
}

fn enabled(level: Level) -> bool {
    level as u8 <= LOG_LEVEL.load(Ordering::Relaxed)
}

pub fn log(level: Level, args: fmt::Arguments<'_>) {
    if !enabled(level) {
        return;
    }

    let mut message = FixedMessage::new();
    let _ = message.write_fmt(args);
    serial_log(level, message.as_str());
    if CONSOLE_LOG_ENABLED.load(Ordering::Relaxed)
        && level as u8 <= CONSOLE_LEVEL.load(Ordering::Relaxed)
    {
        if let Some(show) = SCREEN.get() {
            show(level, message.as_str());
        }
    }
    LOG_BUFFER.push(level, &message);
}

fn serial_log(level: Level, msg: &str) {
    let mut logger = serial::logger();
    let _ = write!(logger, "[{}] ", level.as_str());
    let _ = logger.write_str(msg);
    let _ = logger.write_str("\n");
}

/// Dump with timestamp information
#[allow(dead_code)] // not called yet
pub fn dump_recent_with_timestamp<F>(sink: F)
where
    F: FnMut(Level, usize, &str),
{
    LOG_BUFFER.dump_with_timestamp(sink);
}

/// Get buffer statistics
pub fn get_buffer_stats() -> (usize, usize, u8) {
    LOG_BUFFER.get_stats()
}

/// Set level filter for logs
#[allow(dead_code)] // not called yet
pub fn set_filter_level(level: Option<Level>) {
    unsafe {
        GLOBAL_FILTER.set_level_filter(level);
    }
}

/// Set pattern filter for logs (simple substring match)
pub fn set_filter_pattern(pattern: &str) {
    unsafe {
        GLOBAL_FILTER.set_pattern(pattern);
    }
}

/// Clear all filters
pub fn clear_filters() {
    unsafe {
        GLOBAL_FILTER.set_level_filter(None);
        GLOBAL_FILTER.set_pattern("");
    }
}

/// Dump with filtering support
pub fn dump_filtered<F>(mut sink: F)
where
    F: FnMut(Level, usize, &str),
{
    LOG_BUFFER.dump_with_timestamp(|level, timestamp, message| unsafe {
        if GLOBAL_FILTER.matches(level, message) {
            sink(level, timestamp, message);
        }
    });
}

#[macro_export]
macro_rules! trace_debug {
    ($($arg:tt)*) => {{
        crate::diagnostics::trace::log(crate::diagnostics::trace::Level::Debug, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_info {
    ($($arg:tt)*) => {{
        crate::diagnostics::trace::log(crate::diagnostics::trace::Level::Info, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_warn {
    ($($arg:tt)*) => {{
        crate::diagnostics::trace::log(crate::diagnostics::trace::Level::Warn, core::format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! trace_error {
    ($($arg:tt)*) => {{
        crate::diagnostics::trace::log(crate::diagnostics::trace::Level::Error, core::format_args!($($arg)*));
    }};
}

/// Trace macro with file and line information (for debugging)
#[macro_export]
macro_rules! trace_detailed {
    ($level:expr, $($arg:tt)*) => {{
        let location = format!("{}:{}:{}", file!(), line!(), column!());
        let formatted = format!("[{}] {}", location, core::format_args!($($arg)*));
        crate::diagnostics::trace::log($level, core::format_args!("{}", formatted));
    }};
}

/// Error macro with location information
#[macro_export]
macro_rules! trace_error_with_location {
    ($($arg:tt)*) => {{
        let location = format!("{}:{}", file!(), line!());
        let formatted = format!("ERROR at {} - {}", location, core::format_args!($($arg)*));
        crate::diagnostics::trace::log(crate::diagnostics::trace::Level::Error, core::format_args!("{}", formatted));
    }};
}

/// Trace macro with condition
#[macro_export]
macro_rules! trace_if {
    ($condition:expr, $level:expr, $($arg:tt)*) => {{
        if $condition {
            crate::diagnostics::trace::log($level, core::format_args!($($arg)*));
        }
    }};
}

const LOG_CAPACITY: usize = 256; // Increased from 128
const LOG_LINE_LEN: usize = 200; // Increased from 160

struct LogBuffer {
    lock: AtomicBool,
    head: AtomicUsize,
    levels: UnsafeCell<[u8; LOG_CAPACITY]>,
    timestamps: UnsafeCell<[usize; LOG_CAPACITY]>,
    lengths: UnsafeCell<[u8; LOG_CAPACITY]>,
    data: UnsafeCell<[[u8; LOG_LINE_LEN]; LOG_CAPACITY]>,
}

unsafe impl Sync for LogBuffer {}

impl LogBuffer {
    const fn new() -> Self {
        Self {
            lock: AtomicBool::new(false),
            head: AtomicUsize::new(0),
            levels: UnsafeCell::new([0; LOG_CAPACITY]),
            timestamps: UnsafeCell::new([0; LOG_CAPACITY]),
            lengths: UnsafeCell::new([0; LOG_CAPACITY]),
            data: UnsafeCell::new([[0; LOG_LINE_LEN]; LOG_CAPACITY]),
        }
    }

    fn push(&self, level: Level, message: &FixedMessage) {
        let _guard = LogLock::new(&self.lock);
        let idx = self.head.fetch_add(1, Ordering::Relaxed) % LOG_CAPACITY;
        let timestamp = Timestamp::new().as_usize();

        unsafe {
            (*self.levels.get())[idx] = level as u8;
            (*self.timestamps.get())[idx] = timestamp;

            let slice = message.as_bytes();
            let len = slice.len().min(LOG_LINE_LEN);
            (*self.lengths.get())[idx] = len as u8;
            let target = &mut (*self.data.get())[idx];
            target[..len].copy_from_slice(&slice[..len]);
            if len < LOG_LINE_LEN {
                target[len..].fill(0);
            }
        }
    }

    fn dump_with_timestamp<F>(&self, mut sink: F)
    where
        F: FnMut(Level, usize, &str),
    {
        let _guard = LogLock::new(&self.lock);
        let head = self.head.load(Ordering::Acquire);
        let start = head.saturating_sub(LOG_CAPACITY);
        for seq in start..head {
            let idx = seq % LOG_CAPACITY;
            let len = unsafe { (*self.lengths.get())[idx] } as usize;
            if len == 0 || len > LOG_LINE_LEN {
                continue;
            }

            let level = Level::from_u8(unsafe { (*self.levels.get())[idx] });
            let timestamp = unsafe { (*self.timestamps.get())[idx] };
            let storage = unsafe { &(*self.data.get())[idx] };
            let bytes = &storage[..len];
            if let Ok(text) = str::from_utf8(bytes) {
                sink(level, timestamp, text);
            }
        }
    }

    fn get_stats(&self) -> (usize, usize, u8) {
        let _guard = LogLock::new(&self.lock);
        let head = self.head.load(Ordering::Acquire);
        let count = LOG_CAPACITY.min(head);
        let current_level = LOG_LEVEL.load(Ordering::Relaxed);
        (head, count, current_level)
    }
}

/// Holds the log buffer, with interrupts off so that the holder cannot be preempted while
/// another task waits for it (see SerialGuard in drivers/serial).
struct LogLock<'a> {
    flag: &'a AtomicBool,
    interrupts_were_enabled: bool,
}

impl<'a> LogLock<'a> {
    fn new(flag: &'a AtomicBool) -> Self {
        let interrupts_were_enabled = x86_64::instructions::interrupts::are_enabled();
        x86_64::instructions::interrupts::disable();
        while flag
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
        Self {
            flag,
            interrupts_were_enabled,
        }
    }
}

impl Drop for LogLock<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
        if self.interrupts_were_enabled {
            x86_64::instructions::interrupts::enable();
        }
    }
}

struct FixedMessage {
    buf: [u8; LOG_LINE_LEN],
    len: usize,
}

impl FixedMessage {
    const fn new() -> Self {
        Self {
            buf: [0; LOG_LINE_LEN],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        str::from_utf8(&self.buf[..self.len]).unwrap_or("<invalid utf8>")
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl Write for FixedMessage {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let available = LOG_LINE_LEN.saturating_sub(self.len);
        let slice = s.as_bytes();
        let to_copy = slice.len().min(available);
        self.buf[self.len..self.len + to_copy].copy_from_slice(&slice[..to_copy]);
        self.len += to_copy;
        Ok(())
    }
}
