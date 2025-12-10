use core::{
    cell::UnsafeCell,
    fmt::{self, Write},
    hint::spin_loop,
    str,
    sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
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

    fn from_u8(value: u8) -> Self {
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

    let mut message = FixedMessage::new();
    let _ = message.write_fmt(args);
    serial_log(level, message.as_str());
    LOG_BUFFER.push(level, &message);
}

fn serial_log(level: Level, msg: &str) {
    let mut logger = serial::logger();
    let _ = write!(logger, "[{}] ", level.as_str());
    let _ = logger.write_str(msg);
    let _ = logger.write_str("\n");
}

pub fn dump_recent<F>(mut sink: F)
where
    F: FnMut(Level, &str),
{
    LOG_BUFFER.dump(|level, text| sink(level, text));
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

const LOG_CAPACITY: usize = 128;
const LOG_LINE_LEN: usize = 160;

struct LogBuffer {
    lock: AtomicBool,
    head: AtomicUsize,
    levels: UnsafeCell<[u8; LOG_CAPACITY]>,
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
            lengths: UnsafeCell::new([0; LOG_CAPACITY]),
            data: UnsafeCell::new([[0; LOG_LINE_LEN]; LOG_CAPACITY]),
        }
    }

    fn push(&self, level: Level, message: &FixedMessage) {
        let _guard = LogLock::new(&self.lock);
        let idx = self.head.fetch_add(1, Ordering::Relaxed) % LOG_CAPACITY;
        unsafe {
            (*self.levels.get())[idx] = level as u8;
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

    fn dump<F>(&self, mut sink: F)
    where
        F: FnMut(Level, &str),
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
            let storage = unsafe { &(*self.data.get())[idx] };
            let bytes = &storage[..len];
            if let Ok(text) = str::from_utf8(bytes) {
                sink(level, text);
            }
        }
    }
}

struct LogLock<'a> {
    flag: &'a AtomicBool,
}

impl<'a> LogLock<'a> {
    fn new(flag: &'a AtomicBool) -> Self {
        while flag
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
        Self { flag }
    }
}

impl Drop for LogLock<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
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
