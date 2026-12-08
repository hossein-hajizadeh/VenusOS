#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessState {
    Running,
    Finished,
}

#[derive(Debug)]
pub enum ProcessError {
    TableFull,
    #[allow(dead_code)] // error variant kept for completeness
    InvalidExitCode,
    ProcessNotFound,
    FrameExhausted,
    MapFailed,
    InvalidImage,
    TaskLimitReached,
    /// A file given as the program's input or output could not be opened.
    StdioUnavailable,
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
#[allow(dead_code)] // not called yet
pub struct ProcessInfo {
    pub pid: u16,
    pub state_ptr: *const ProcessState,
    pub exit_code: Option<i32>,
    pub is_user_space: bool,
}

impl ProcessInfo {
    /// Get state name as string
    #[allow(dead_code)] // not called yet
    pub fn get_state_name(&self) -> &'static str {
        unsafe {
            match *self.state_ptr {
                ProcessState::Running => "Running",
                ProcessState::Finished => "Finished",
            }
        }
    }

    /// Get process type as string
    #[allow(dead_code)] // not called yet
    pub fn get_type_name(&self) -> &'static str {
        if self.is_user_space {
            "User"
        } else {
            "Kernel"
        }
    }
}
