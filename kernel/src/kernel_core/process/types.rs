use core::sync::atomic::{AtomicU16, Ordering};
use x86_64::registers::control::Cr3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessState {
    Running,
    Finished,
}

#[derive(Debug)]
pub enum ProcessError {
    TableFull,
    InvalidExitCode,
    ProcessNotFound,
    FrameExhausted,
    MapFailed,
    InvalidImage,
    TaskLimitReached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitStatus(pub i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessId(u16);

impl ProcessId {
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// Process information for debugging
#[derive(Clone, Copy)]
pub struct ProcessInfo {
    pub pid: u16,
    pub state_ptr: *const ProcessState,
    pub exit_code: Option<i32>,
    pub is_user_space: bool,
}

impl ProcessInfo {
    /// Get state name as string
    pub fn get_state_name(&self) -> &'static str {
        unsafe {
            match *self.state_ptr {
                ProcessState::Running => "Running",
                ProcessState::Finished => "Finished",
            }
        }
    }

    /// Get process type as string
    pub fn get_type_name(&self) -> &'static str {
        if self.is_user_space {
            "User"
        } else {
            "Kernel"
        }
    }
}
