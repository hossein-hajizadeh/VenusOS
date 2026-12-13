use crate::trace_info;

use core::mem::size_of;
use core::sync::atomic::{AtomicBool, Ordering};

use x86_64::instructions::{hlt, interrupts};

use crate::process::ProcessHandle;

mod accounting;
mod context;
mod queue;
mod schedule;
mod spawn;
mod task;
mod timer;

pub use accounting::{halt, usage, user_and_idle_ticks};
pub use spawn::{spawn, spawn_user};
pub use task::{TaskId, TaskState};

pub use schedule::kill_task_by_pid;
pub use timer::tick;

const MAX_TASKS: usize = 8;
const STACK_SIZE: usize = 0x4000;

static STARTED: AtomicBool = AtomicBool::new(false);
static INIT_DONE: AtomicBool = AtomicBool::new(false);
static NEED_RESCHED: AtomicBool = AtomicBool::new(false);

type Stack = [u8; STACK_SIZE];

static mut TASKS: [Option<task::Task>; MAX_TASKS] = [None; MAX_TASKS];
static mut STACKS: [Stack; MAX_TASKS] = [[0; STACK_SIZE]; MAX_TASKS];
pub static mut READY_QUEUE: queue::ReadyQueue = queue::ReadyQueue::new();
static mut CURRENT_TASK: Option<usize> = None;
static mut BOOT_STACK: u64 = 0;

pub fn init() {
    if INIT_DONE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        trace_info!(
            "[SCHED] trampoline={:#x}, idle_stack_base={:#x}",
            thread_trampoline as *const () as usize,
            unsafe { STACKS[0].as_ptr() as usize }
        );
        interrupts::without_interrupts(|| {
            spawn::spawn_idle().expect("failed to create idle task");
        });
    }
}

pub fn start() -> ! {
    accounting::start();
    STARTED.store(true, Ordering::Release);
    interrupts::without_interrupts(|| unsafe {
        if READY_QUEUE.is_empty() {
            panic!("scheduler: no tasks to run");
        }
        let Some(next_id) = READY_QUEUE.pop() else {
            panic!("scheduler: empty ready queue");
        };
        schedule::switch_to(None, next_id);
    });
    unreachable!("scheduler::start returned");
}

pub fn yield_now() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    schedule::schedule(true);
}

pub fn maybe_yield() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    if NEED_RESCHED.swap(false, Ordering::AcqRel) {
        schedule::schedule(true);
    }
}

#[allow(dead_code)] // not called yet
pub fn block_current() {
    schedule::block_current_internal(None);
}

/// Block the current task for `delay_ticks` timer ticks; the timer tick makes it ready again.
pub fn sleep(delay_ticks: u64) {
    let wake_at = timer::ticks().saturating_add(delay_ticks);
    schedule::block_current_internal(Some(wake_at));
    crate::process::end_if_killed();
}

pub fn preempt() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    if !NEED_RESCHED.swap(false, Ordering::AcqRel) {
        return;
    }
    unsafe {
        // Called from the timer interrupt: interrupts are off, and iretq turns them back on.
        schedule::schedule_impl(true, false);
    }
}

pub fn trigger_reschedule() {
    NEED_RESCHED.store(true, Ordering::Release);
}

fn allocate_slot() -> Option<usize> {
    for idx in 0..MAX_TASKS {
        if unsafe { TASKS[idx].is_none() } {
            return Some(idx);
        }
    }
    None
}

unsafe fn prepare_stack(slot: usize) -> (u64, u64) {
    let stack = &mut STACKS[slot];
    let mut top = stack.as_ptr() as u64 + STACK_SIZE as u64;
    top &= !0xF;
    let mut sp = top;

    sp -= size_of::<u64>() as u64;
    *(sp as *mut u64) = thread_trampoline as *const () as u64;

    sp -= size_of::<u64>() as u64; // rbp
    *(sp as *mut u64) = 0;
    sp -= size_of::<u64>() as u64; // rbx
    *(sp as *mut u64) = 0;
    sp -= size_of::<u64>() as u64; // r12
    *(sp as *mut u64) = 0;
    sp -= size_of::<u64>() as u64; // r13
    *(sp as *mut u64) = 0;
    sp -= size_of::<u64>() as u64; // r14
    *(sp as *mut u64) = 0;
    sp -= size_of::<u64>() as u64; // r15
    *(sp as *mut u64) = 0;

    (sp, top)
}

extern "C" fn thread_trampoline() -> ! {
    let (entry, pid, is_user) = interrupts::without_interrupts(|| unsafe {
        let current = CURRENT_TASK.expect("no current task");
        let task = TASKS[current].as_ref().expect("task missing entry");
        (task.entry, task.process.id().raw(), task.is_user_mode)
    });

    // A new task arrives here with interrupts off (they stay off through the switch).
    interrupts::enable();
    trace_info!("[SCHED] entering task for PID {} (user={})", pid, is_user);
    entry();
    finish_current();
}

pub fn finish_current() -> ! {
    interrupts::without_interrupts(|| unsafe {
        if let Some(id) = CURRENT_TASK {
            if let Some(task) = TASKS[id].as_mut() {
                task.state = task::TaskState::Finished;
            }
        }
        schedule::schedule(false);
    });

    loop {
        hlt();
    }
}

/// Get all active tasks for debugging
#[allow(dead_code)] // not called yet
pub fn get_all_tasks() -> alloc::vec::Vec<task::TaskInfo> {
    let mut tasks = alloc::vec::Vec::new();

    interrupts::without_interrupts(|| unsafe {
        for (idx, slot) in TASKS.iter().enumerate() {
            if let Some(task) = slot {
                tasks.push(task::TaskInfo {
                    task_id: idx,
                    pid: task.process.id().raw(),
                    state_ptr: &task.state as *const task::TaskState,
                    is_user_mode: task.is_user_mode,
                    entry_fn: task.entry as usize,
                });
            }
        }
    });

    tasks
}

/// Set the FS base of the current task (see [`task::Task::fs_base`]) and load it into the CPU.
pub fn set_current_fs_base(value: u64) {
    interrupts::without_interrupts(|| unsafe {
        if let Some(task) = CURRENT_TASK.and_then(|id| TASKS[id].as_mut()) {
            task.fs_base = value;
        }
        crate::arch::x86_64::syscall_entry::set_fs_base(value);
    });
}

/// The FS base of the current task.
pub fn current_fs_base() -> u64 {
    interrupts::without_interrupts(|| unsafe {
        CURRENT_TASK
            .and_then(|id| TASKS[id].as_ref())
            .map(|task| task.fs_base)
            .unwrap_or(0)
    })
}

/// The number of the running task.
pub fn current_task_id() -> Option<usize> {
    interrupts::without_interrupts(|| unsafe { CURRENT_TASK })
}

/// Return the process handle associated with the currently running task.
pub fn current_process_handle() -> Option<ProcessHandle> {
    interrupts::without_interrupts(|| unsafe {
        CURRENT_TASK.and_then(|id| TASKS[id].as_ref().map(|task| task.process))
    })
}
