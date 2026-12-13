use crate::process::{self, ProcessHandle};

use super::{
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
    x86_64::instructions::interrupts::without_interrupts(|| {
        spawn_task(entry, process_handle, false)
    })
}

pub fn spawn_user(
    entry: ThreadFn,
    process_handle: ProcessHandle,
) -> Result<TaskId, super::task::SpawnError> {
    x86_64::instructions::interrupts::without_interrupts(|| spawn_task(entry, process_handle, true))
}

fn spawn_task(
    entry: ThreadFn,
    process_handle: ProcessHandle,
    is_user_mode: bool,
) -> Result<TaskId, super::task::SpawnError> {
    let slot = allocate_slot().ok_or(super::task::SpawnError::NoSlots)?;
    let (stack_ptr, kernel_stack_top) = unsafe { prepare_stack(slot) };

    let task = Task {
        id: slot,
        stack_ptr,
        kernel_stack_top,
        entry,
        state: super::task::TaskState::Ready,
        wake_tick: None,
        process: process_handle,
        is_user_mode,
        fs_base: 0,
        fpu: crate::arch::x86_64::fpu::initial(),
        cpu_cycles: 0,
        run_start: 0,
        halted: false,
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
    spawn_task(idle_thread, process::kernel_process(), false)
}

/// Runs when nothing else can. It hands the CPU to any task that is ready and sleeps only when
/// there is none; it used to sleep first, which held up every task behind it until the next
/// timer tick.
fn idle_thread() {
    use x86_64::instructions::interrupts;
    loop {
        super::yield_now();
        interrupts::disable();
        // Interrupts come back on in the same instruction as hlt, so a task made ready between
        // the check and hlt still wakes us.
        if unsafe { super::READY_QUEUE.is_empty() } {
            interrupts::enable_and_hlt();
        } else {
            interrupts::enable();
        }
    }
}
