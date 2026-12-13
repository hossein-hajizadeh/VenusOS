use crate::{arch::x86_64::fpu::FpuState, process::ProcessHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Blocked,
    Finished,
}

#[derive(Clone, Copy)]
pub struct Task {
    #[allow(dead_code)] // kept for debugging
    pub id: usize,
    pub stack_ptr: u64,
    pub kernel_stack_top: u64,
    pub entry: ThreadFn,
    pub state: TaskState,
    pub wake_tick: Option<u64>,
    pub process: ProcessHandle,
    pub is_user_mode: bool,
    /// The FS segment base of a user task: a C program keeps its thread-local data there
    /// (set with `arch_prctl`). Loaded into the CPU whenever the task is switched in.
    pub fs_base: u64,
    /// The SSE and x87 registers of a user task while it is not running.
    pub fpu: FpuState,
    /// CPU time so far, and when the part not counted yet began (see `accounting`).
    pub cpu_cycles: u64,
    pub run_start: u64,
    pub halted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskId(pub usize);

#[derive(Debug)]
pub enum SpawnError {
    NoSlots,
}

pub type ThreadFn = fn();

/// Task information for debugging
#[derive(Clone, Copy)]
#[allow(dead_code)] // not called yet
pub struct TaskInfo {
    pub task_id: usize,
    pub pid: u16,
    pub state_ptr: *const TaskState,
    pub is_user_mode: bool,
    pub entry_fn: usize,
}
