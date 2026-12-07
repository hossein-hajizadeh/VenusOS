use core::sync::atomic::{AtomicU64, Ordering};

use crate::kernel_core::scheduler::{TaskState, READY_QUEUE, STARTED, TASKS};

static TICKS: AtomicU64 = AtomicU64::new(0);

pub fn tick() {
    let now = TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if STARTED.load(Ordering::Acquire) {
        unsafe {
            wake_expired_tasks(now);
        }
        // NEED_RESCHED is handled in mod.rs, just trigger rescheduling
        super::trigger_reschedule();
    }
}

#[allow(dead_code)] // not called yet
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

unsafe fn wake_expired_tasks(now: u64) {
    for (idx, slot) in TASKS.iter_mut().enumerate() {
        if let Some(task) = slot {
            if task.state == TaskState::Blocked {
                if let Some(deadline) = task.wake_tick {
                    if deadline <= now {
                        task.state = TaskState::Ready;
                        task.wake_tick = None;
                        READY_QUEUE.push(idx);
                        super::trigger_reschedule();
                    }
                }
            }
        }
    }
}
