//! Scheduling logic module for the VenusOS scheduler

use crate::kernel_core::process::AddressSpace;
use crate::kernel_core::scheduler::task::TaskState;

use crate::kernel_core::scheduler::queue::ReadyQueue;
use crate::kernel_core::scheduler::spawn::{clear_reschedule, get_task};
use crate::kernel_core::scheduler::MAX_TASKS;
use crate::kernel_core::scheduler::{
    boot_stack, current_task_slot, get_task_mut, set_current_task,
};
use x86_64::instructions::interrupts;
use x86_64::registers::control::Cr3;

use spin::Mutex;

static READY_QUEUE: Mutex<ReadyQueue> = Mutex::new(ReadyQueue::new());

pub fn schedule(requeue_current: bool) {
    let were_enabled = interrupts::are_enabled();
    unsafe {
        schedule_impl(requeue_current, were_enabled, false);
    }
}

unsafe fn schedule_impl(requeue_current: bool, were_enabled: bool, from_interrupt: bool) {
    interrupts::disable();

    reclaim_finished();

    let prev = current_task_slot();
    if let Some(prev_id) = prev {
        if requeue_current {
            if let Some(task) = get_task_mut(prev_id) {
                if task.state == TaskState::Running {
                    task.set_ready();
                    READY_QUEUE.lock().push(prev_id);
                }
            }
        }
    }

    let next_id = loop {
        let Some(candidate) = READY_QUEUE.lock().pop() else {
            if were_enabled {
                interrupts::enable();
            } else {
                interrupts::disable();
            }
            return;
        };

        if let Some(task) = get_task_mut(candidate) {
            if task.state == TaskState::Ready {
                break candidate;
            }
        }
    };

    if Some(next_id) == prev {
        if let Some(task) = get_task_mut(next_id) {
            task.set_running();
        }
        if were_enabled {
            interrupts::enable();
        } else {
            interrupts::disable();
        }
        return;
    }

    let enable_on_switch = were_enabled || from_interrupt;
    if enable_on_switch {
        interrupts::enable();
    }

    switch_to(prev, next_id);

    interrupts::disable();

    if were_enabled {
        interrupts::enable();
    } else {
        interrupts::disable();
    }
}

fn reclaim_finished() {
    let current = current_task_slot();
    for idx in 0..MAX_TASKS {
        if Some(idx) == current {
            continue;
        }
        if let Some(task) = unsafe { get_task_mut(idx) } {
            if task.state == TaskState::Finished {
                // Mark task slot as None to free it
                // This will be done by the actual task cleanup
            }
        }
    }
}

pub unsafe fn switch_to(prev: Option<usize>, next: usize) -> ! {
    let next_stack = {
        let task: &mut Task = get_task_mut(next).expect("next task missing");
        let space = task.process.address_space();
        activate_address_space(space);
        task.set_running();
        task.stack_ptr
    };

    let prev_storage: *mut u64 = match prev {
        Some(id) => get_task_mut(id)
            .map(|task| &mut task.stack_ptr as *mut u64)
            .expect("current task missing"),
        None => boot_stack(),
    };

    set_current_task(Some(next));
    context::switch(prev_storage, next_stack);
}

fn activate_address_space(space: AddressSpace) {
    let (current, flags) = Cr3::read();
    let target = space.cr3_frame();
    if current != target {
        unsafe {
            Cr3::write(target, flags);
        }
    }
}

extern "C" fn thread_trampoline() -> ! {
    let entry = interrupts::without_interrupts(|| {
        let current = current_task_slot().expect("no current task");
        unsafe {
            get_task(current)
                .map(|t| t.entry)
                .expect("task missing entry")
        }
    });

    interrupts::enable();
    entry();
    super::finish_current();
}

/// Get access to the ready queue for internal use
pub fn ready_queue() -> &'static Mutex<ReadyQueue> {
    &READY_QUEUE
}

/// Wake a specific task by ID
pub fn wake_task(task_id: usize) -> bool {
    let mut woke = false;
    interrupts::without_interrupts(|| unsafe {
        if let Some(task) = get_task_mut(task_id) {
            if task.state == TaskState::Blocked {
                task.set_ready();
                READY_QUEUE.lock().push(task_id);
                clear_reschedule();
                woke = true;
            }
        }
    });
    woke
}

/// Block the current task
pub fn block_current(wake_at: Option<u64>) {
    let were_enabled = interrupts::are_enabled();
    interrupts::disable();
    unsafe {
        if let Some(id) = current_task_slot() {
            if let Some(task) = get_task_mut(id) {
                task.set_blocked(wake_at);
            }
        }
    }
    if were_enabled {
        interrupts::enable();
    }
    schedule(false);
}

mod context {
    #[unsafe(naked)]
    pub unsafe extern "C" fn switch(prev: *mut u64, next: u64) {
        core::arch::naked_asm!(
            "push rbp",
            "push rbx",
            "push r12",
            "push r13",
            "push r14",
            "push r15",
            "mov [rdi], rsp",
            "mov rsp, rsi",
            "pop r15",
            "pop r14",
            "pop r13",
            "pop r12",
            "pop rbx",
            "pop rbp",
            "ret",
        );
    }
}
