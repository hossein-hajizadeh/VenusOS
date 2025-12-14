//! Timer and scheduling module for the VenusOS scheduler

use crate::kernel_core::scheduler::queue::ReadyQueue;
use crate::kernel_core::scheduler::schedule::ready_queue;
use crate::kernel_core::scheduler::spawn::{clear_reschedule, is_started};
use crate::kernel_core::scheduler::task::TaskState;
use crate::kernel_core::scheduler::{get_task_mut, MAX_TASKS};

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

static TICKS: AtomicU64 = AtomicU64::new(0);
static INIT_DONE: AtomicBool = AtomicBool::new(false);

/// Initialize the timer module
pub fn init() {
    if INIT_DONE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        // Timer initialization complete
    }
}

/// Handle a timer tick
pub fn tick() {
    let now = TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);

    if is_started() {
        unsafe {
            wake_expired_tasks(now);
        }
        clear_reschedule();
    }
}

/// Get the current tick count
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

/// Block the current task until a specific tick
pub fn sleep(delay_ticks: u64) {
    let wake_at = ticks().saturating_add(delay_ticks);
    block_current_internal(Some(wake_at));
}

/// Block the current task
pub fn block_current() {
    block_current_internal(None);
}

fn block_current_internal(wake_at: Option<u64>) {
    use x86_64::instructions::interrupts;

    let were_enabled = interrupts::are_enabled();
    interrupts::disable();

    unsafe {
        if let Some(id) = super::current_task_slot() {
            if let Some(task) = get_task_mut(id) {
                task.set_blocked(wake_at);
            }
        }
    }

    if were_enabled {
        interrupts::enable();
    }

    super::schedule(false);
}

/// Wake up a specific task
pub fn wake(task_id: usize) -> bool {
    use x86_64::instructions::interrupts;

    let mut woke = false;
    interrupts::without_interrupts(|| unsafe {
        if let Some(task) = get_task_mut(task_id) {
            if task.state == TaskState::Blocked {
                task.set_ready();
                ready_queue().lock().push(task_id);
                clear_reschedule();
                woke = true;
            }
        }
    });
    woke
}

/// Handle preemption
pub fn preempt() {
    if !is_started() {
        return;
    }

    if !clear_reschedule() {
        return;
    }

    unsafe {
        super::schedule_impl(true, false, true);
    }
}

unsafe fn wake_expired_tasks(now: u64) {
    for idx in 0..MAX_TASKS {
        if let Some(task) = get_task_mut(idx) {
            if task.state == TaskState::Blocked {
                if let Some(deadline) = task.wake_tick {
                    if deadline <= now {
                        task.set_ready();
                        ready_queue().lock().push(idx);
                    }
                }
            }
        }
    }
}

/// Yield the current task
pub fn yield_now() {
    if !is_started() {
        return;
    }
    super::schedule(true);
}

/// Maybe yield if reschedule is needed
pub fn maybe_yield() {
    if !is_started() {
        return;
    }
    if clear_reschedule() {
        super::schedule(true);
    }
}
