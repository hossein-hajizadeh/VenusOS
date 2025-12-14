use crate::kernel_core::process::{self, ProcessHandle};

use super::{
    queue::ReadyQueue,
    task::{Task, TaskId, ThreadFn},
    {allocate_slot, prepare_stack, NEED_RESCHED, READY_QUEUE, STARTED, TASKS},
};

pub fn spawn(entry: ThreadFn) -> Result<TaskId, super::task::SpawnError> {
    spawn_in(entry, process::kernel_process())
}

pub fn spawn_in(
    entry: ThreadFn,
    process_handle: ProcessHandle,
) -> Result<TaskId, super::task::SpawnError> {
    x86_64::instructions::interrupts::without_interrupts(|| spawn_task(entry, process_handle))
}

fn spawn_task(
    entry: ThreadFn,
    process_handle: ProcessHandle,
) -> Result<TaskId, super::task::SpawnError> {
    let slot = allocate_slot().ok_or(super::task::SpawnError::NoSlots)?;
    let stack_ptr = unsafe { prepare_stack(slot) };

    let task = Task {
        id: slot,
        stack_ptr,
        entry,
        state: super::task::TaskState::Ready,
        wake_tick: None,
        process: process_handle,
        is_user_mode: false,
    };
    unsafe {
        TASKS[slot] = Some(task);
        READY_QUEUE.push(slot);
        if STARTED.load(core::sync::atomic::Ordering::Acquire) {
            NEED_RESCHED.store(true, core::sync::atomic::Ordering::Release);
        }
    }
    Ok(TaskId(slot))
}

pub fn spawn_idle() -> Result<TaskId, super::task::SpawnError> {
    spawn_task(idle_thread, process::kernel_process())
}

fn idle_thread() {
    loop {
        x86_64::instructions::hlt();
        super::yield_now();
    }
}
