//! Task management module for the VenusOS scheduler

use crate::kernel_core::process::ProcessHandle;

pub type ThreadFn = fn();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Blocked,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskId(pub usize);

#[derive(Clone, Copy)]
pub struct Task {
    pub id: usize,
    pub stack_ptr: u64,
    pub entry: ThreadFn,
    pub state: TaskState,
    pub wake_tick: Option<u64>,
    pub process: ProcessHandle,
    pub is_user_mode: bool,
}

/// Task information for debugging
#[derive(Clone, Copy)]
pub struct TaskInfo {
    pub task_id: usize,
    pub pid: u16,
    pub state_ptr: *const TaskState,
    pub is_user_mode: bool,
    pub entry_fn: usize,
}

impl Task {
    pub const fn new(id: usize, stack_ptr: u64, entry: ThreadFn, process: ProcessHandle) -> Self {
        Self {
            id,
            stack_ptr,
            entry,
            state: TaskState::Ready,
            wake_tick: None,
            process,
            is_user_mode: false,
        }
    }

    pub fn set_user_mode(&mut self) {
        self.is_user_mode = true;
    }

    pub fn set_blocked(&mut self, wake_tick: Option<u64>) {
        self.state = TaskState::Blocked;
        self.wake_tick = wake_tick;
    }

    pub fn set_ready(&mut self) {
        self.state = TaskState::Ready;
        self.wake_tick = None;
    }

    pub fn set_running(&mut self) {
        self.state = TaskState::Running;
        self.wake_tick = None;
    }

    pub fn set_finished(&mut self) {
        self.state = TaskState::Finished;
        self.wake_tick = None;
    }
}
