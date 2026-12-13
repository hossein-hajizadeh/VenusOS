use crate::arch::x86_64::fpu;
use crate::process::AddressSpace;
use crate::scheduler::{accounting, TaskState, CURRENT_TASK, NEED_RESCHED, READY_QUEUE, TASKS};
use x86_64::VirtAddr;

pub fn schedule(requeue_current: bool) {
    let were_enabled = x86_64::instructions::interrupts::are_enabled();
    unsafe {
        schedule_impl(requeue_current, were_enabled);
    }
}

pub unsafe fn schedule_impl(requeue_current: bool, were_enabled: bool) {
    x86_64::instructions::interrupts::disable();

    reclaim_finished();

    let prev = CURRENT_TASK;
    if let Some(prev_id) = prev {
        if requeue_current {
            if let Some(task) = TASKS[prev_id].as_mut() {
                if task.state == TaskState::Running {
                    task.state = TaskState::Ready;
                    READY_QUEUE.push(prev_id);
                }
            }
        }
    }

    let next_id = loop {
        let Some(candidate) = READY_QUEUE.pop() else {
            if were_enabled {
                x86_64::instructions::interrupts::enable();
            } else {
                x86_64::instructions::interrupts::disable();
            }
            return;
        };

        if let Some(task) = TASKS[candidate].as_ref() {
            if task.state == TaskState::Ready {
                break candidate;
            }
        }
    };

    if Some(next_id) == prev {
        if let Some(task) = TASKS[next_id].as_mut() {
            task.state = TaskState::Running;
        }
        if were_enabled {
            x86_64::instructions::interrupts::enable();
        } else {
            x86_64::instructions::interrupts::disable();
        }
        return;
    }

    // Interrupts stay off through the switch. They used to be switched on here, before
    // CURRENT_TASK and the task states were in step with the stack in use: a timer tick in that
    // window ran the scheduler again on top of this one, and the task being switched out ended
    // up marked Running but in no queue, so it never ran again. Each task puts back its own
    // interrupt state once it runs again: below for a task that called schedule, iretq for a
    // task stopped in an interrupt, thread_trampoline for a new task.

    let _prev_pid = prev.and_then(|id| TASKS[id].as_ref().map(|t| t.process.id().raw()));
    let _next_pid = TASKS[next_id]
        .as_ref()
        .map(|t| t.process.id().raw())
        .unwrap_or(0);
    /*  trace_info!(
        "[SCHED] switch {:?} -> {} (user={})",
        prev_pid,
        next_pid,
        TASKS[next_id].as_ref().map(|t| t.is_user_mode).unwrap_or(false)
    );*/

    switch_to(prev, next_id);

    x86_64::instructions::interrupts::disable();

    if were_enabled {
        x86_64::instructions::interrupts::enable();
    } else {
        x86_64::instructions::interrupts::disable();
    }
}

fn reclaim_finished() {
    let current = unsafe { CURRENT_TASK };
    for (idx, slot) in unsafe { TASKS.iter_mut().enumerate() } {
        if Some(idx) == current {
            continue;
        }
        if matches!(slot.as_ref().map(|t| t.state), Some(TaskState::Finished)) {
            *slot = None;
        }
    }
}

#[allow(dead_code)] // not called yet
pub fn block_current_internal(wake_at: Option<u64>) {
    let were_enabled = x86_64::instructions::interrupts::are_enabled();
    x86_64::instructions::interrupts::disable();
    unsafe {
        if let Some(id) = CURRENT_TASK {
            if let Some(task) = TASKS[id].as_mut() {
                task.state = TaskState::Blocked;
                task.wake_tick = wake_at;
            }
        }
    }
    if were_enabled {
        x86_64::instructions::interrupts::enable();
    }
    schedule(false);
}

pub unsafe fn switch_to(prev: Option<usize>, next: usize) {
    // The floating point registers of a user program that stops (kernel tasks do not use
    // them, see arch::x86_64::fpu).
    if let Some(task) = prev.and_then(|id| TASKS[id].as_mut()) {
        accounting::charge(task);
        if task.is_user_mode {
            fpu::save(&mut task.fpu);
        }
    }

    let next_stack = {
        let task = TASKS[next].as_mut().expect("next task missing");
        let space = task.process.address_space();
        activate_address_space(space);
        if task.is_user_mode {
            // Both ways into the kernel from user mode start on this task's kernel stack:
            // an interrupt or `int 0x80` through the TSS, the `syscall` instruction through
            // the stack pointer its entry stub loads.
            crate::arch::x86_64::gdt::set_privilege_stack(VirtAddr::new(task.kernel_stack_top));
            crate::arch::x86_64::syscall_entry::set_kernel_stack(task.kernel_stack_top);
            crate::arch::x86_64::syscall_entry::set_fs_base(task.fs_base);
            fpu::restore(&task.fpu);
        }
        task.state = TaskState::Running;
        task.wake_tick = None;
        accounting::begin(task);
        task.stack_ptr
    };

    let prev_storage: *mut u64 = match prev {
        Some(id) => TASKS[id]
            .as_mut()
            .map(|task| &mut task.stack_ptr as *mut u64)
            .expect("current task missing"),
        None => super::BOOT_STACK as *mut u64,
    };

    CURRENT_TASK = Some(next);
    super::context::switch(prev_storage, next_stack);
}

fn activate_address_space(space: AddressSpace) {
    let (current, flags) = x86_64::registers::control::Cr3::read();
    let target = space.cr3_frame();
    if current != target {
        unsafe {
            x86_64::registers::control::Cr3::write(target, flags);
        }
    }
}

#[allow(dead_code)] // not called yet
pub fn wake(task_id: super::task::TaskId) -> bool {
    let mut woke = false;
    x86_64::instructions::interrupts::without_interrupts(|| unsafe {
        let idx = task_id.0;
        if let Some(task) = TASKS[idx].as_mut() {
            if matches!(task.state, TaskState::Blocked) {
                task.state = TaskState::Ready;
                task.wake_tick = None;
                READY_QUEUE.push(idx);
                NEED_RESCHED.store(true, core::sync::atomic::Ordering::Release);
                woke = true;
            }
        }
    });
    woke
}

#[allow(dead_code)] // not called yet
pub fn kill_task_by_pid(pid: u16) {
    x86_64::instructions::interrupts::without_interrupts(|| unsafe {
        for (idx, slot) in TASKS.iter_mut().enumerate() {
            if let Some(task) = slot {
                if task.process.id().raw() == pid {
                    if task.state != TaskState::Finished {
                        task.state = TaskState::Finished;
                        crate::trace_info!(
                            "[SCHEDULER] Task {} (PID: {}) marked as finished",
                            idx,
                            pid
                        );
                    }
                    break;
                }
            }
        }
    });
}
