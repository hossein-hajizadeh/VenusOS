

//! VenusOS Scheduler - Modular Implementation
//! 
//! This module has been refactored into separate modules for better organization:
//! - task.rs: Task structures and management
//! - queue.rs: Ready queue implementation
//! - spawn.rs: Task spawning functionality
//! - schedule.rs: Main scheduling logic
//! - timer.rs: Timer and sleep functionality
//! - context.rs: Assembly context switching

use crate::trace_info;

pub mod task;
pub mod queue;
pub mod spawn;
pub mod schedule;
pub mod timer;

// Re-export public API
pub use task::{TaskState, TaskId, Task, ThreadFn, TaskInfo};
pub use queue::ReadyQueue;
pub use spawn::{spawn, spawn_in, SpawnError, get_task, get_task_mut};

// Constants
pub const MAX_TASKS: usize = 8;
pub const STACK_SIZE: usize = 0x4000;

/// Initialize the scheduler
pub fn init() {
    timer::init();
    
    // Spawn idle task
    if let Err(e) = spawn::spawn_idle() {
        panic!("scheduler: failed to create idle task: {:?}", e);
    }
}

/// Start the scheduler (never returns)
pub fn start() -> ! {
    spawn::mark_started();
    
    x86_64::instructions::interrupts::without_interrupts(|| {
        if ready_queue().lock().is_empty() {
            panic!("scheduler: no tasks to run");
        }
        
        if let Some(next_id) = ready_queue().lock().pop() {
            schedule::switch_to(None, next_id);
        } else {
            panic!("scheduler: empty ready queue");
        }
    });
    
    unreachable!("scheduler::start returned");
}

/// Yield the current task
pub fn yield_now() {
    timer::yield_now();
}

/// Maybe yield if reschedule is needed
pub fn maybe_yield() {
    timer::maybe_yield();
}

/// Block the current task
pub fn block_current() {
    timer::block_current();
}

/// Sleep for a specified number of ticks
pub fn sleep(delay_ticks: u64) {
    timer::sleep(delay_ticks);
}

/// Wake a specific task
pub fn wake(task_id: usize) -> bool {
    timer::wake(task_id)
}

/// Handle timer tick
pub fn tick() {
    timer::tick();
}

/// Get current tick count
pub fn ticks() -> u64 {
    timer::ticks()
}

/// Handle preemption
pub fn preempt() {
    timer::preempt();
}

/// Finish the current task (never returns)
pub fn finish_current() -> ! {
    use x86_64::instructions::interrupts;
    
    interrupts::without_interrupts(|| {
        if let Some(id) = spawn::current_task_slot() {
            if let Some(task) = spawn::get_task_mut(id) {
                task.set_finished();
            }
        }
        schedule::schedule(false);
    });
    
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

/// Switch to a task (internal function)
pub fn switch_to(prev: Option<usize>, next: usize) -> ! {
    schedule::switch_to(prev, next);
}

/// Get ready queue access
pub fn ready_queue() -> &'static spin::Mutex<queue::ReadyQueue> {
    schedule::ready_queue()
}

/// Get ready queue lock (for spawn module)
pub fn ready_queue_lock() -> spin::MutexGuard<'static, queue::ReadyQueue> {
    ready_queue().lock()
}

/// Get current task slot
pub fn current_task_slot() -> Option<usize> {
    spawn::current_task_slot()
}

/// Set current task slot
pub fn set_current_task(slot: Option<usize>) {
    spawn::set_current_task(slot);
}

/// Get boot stack pointer
pub fn boot_stack() -> *mut u64 {
    spawn::boot_stack()
}

/// Get current task info for debugging
pub fn get_all_tasks() -> alloc::vec::Vec<TaskInfo> {
    let mut tasks = alloc::vec::Vec::new();
    
    use x86_64::instructions::interrupts;
    interrupts::without_interrupts(|| {
        for idx in 0..MAX_TASKS {
            if let Some(task) = unsafe { spawn::get_task(idx) } {
                tasks.push(TaskInfo {
                    task_id: idx,
                    pid: task.process.id().raw(),
                    state_ptr: &task.state as *const TaskState,
                    is_user_mode: task.is_user_mode,
                    entry_fn: task.entry as usize,
                });
            }
        }
    });
    
    tasks
}

/// Kill a task by process ID
pub fn kill_task_by_pid(pid: u16) {
    use x86_64::instructions::interrupts;
    
    interrupts::without_interrupts(|| {
        for idx in 0..MAX_TASKS {
            if let Some(task) = unsafe { spawn::get_task_mut(idx) } {
                if task.process.id().raw() == pid {
                    if task.state != TaskState::Finished {
                        task.set_finished();
                        trace_info!("[SCHEDULER] Task {} (PID: {}) marked as finished", idx, pid);
                    }
                    break;
                }
            }
        }
    });
}

/// Thread trampoline (called when a task starts)
pub extern "C" fn thread_trampoline() -> ! {
    schedule::thread_trampoline()
}
