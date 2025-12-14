//! Task spawning module for the VenusOS scheduler

use crate::kernel_core::process::{self, ProcessHandle};
use crate::kernel_core::scheduler::task::{Task, ThreadFn};
use crate::kernel_core::scheduler::{MAX_TASKS, STACK_SIZE};

use core::{
    mem::size_of,
    sync::atomic::{AtomicBool, Ordering},
};

static mut TASKS: [Option<Task>; MAX_TASKS] = [None; MAX_TASKS];
static mut STACKS: [[u8; STACK_SIZE]; MAX_TASKS] = [[0; STACK_SIZE]; MAX_TASKS];
static mut CURRENT_TASK: Option<usize> = None;
static mut BOOT_STACK: u64 = 0;

// Internal state
static STARTED: AtomicBool = AtomicBool::new(false);
static NEED_RESCHED: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub enum SpawnError {
    NoSlots,
}

/// Spawn a new task with the given entry function
pub fn spawn(entry: ThreadFn) -> Result<usize, SpawnError> {
    spawn_in(entry, process::kernel_process())
}

/// Spawn a new task in the given process
pub fn spawn_in(entry: ThreadFn, process_handle: ProcessHandle) -> Result<usize, SpawnError> {
    let slot = allocate_slot().ok_or(SpawnError::NoSlots)?;
    let stack_ptr = unsafe { prepare_stack(slot) };

    let task = Task::new(slot, stack_ptr, entry, process_handle);

    unsafe {
        TASKS[slot] = Some(task);
        if STARTED.load(Ordering::Acquire) {
            // Add to ready queue if scheduler is already running
            super::ready_queue_lock().push(slot);
            NEED_RESCHED.store(true, Ordering::Release);
        }
    }

    Ok(slot)
}

/// Spawn the idle task
pub fn spawn_idle() -> Result<usize, SpawnError> {
    spawn_in(idle_thread, process::kernel_process())
}

fn allocate_slot() -> Option<usize> {
    for idx in 0..MAX_TASKS {
        unsafe {
            if TASKS[idx].is_none() {
                return Some(idx);
            }
        }
    }
    None
}

unsafe fn prepare_stack(slot: usize) -> u64 {
    let stack = &mut STACKS[slot];
    let mut sp = stack.as_ptr() as u64 + STACK_SIZE as u64;
    sp &= !0xF; // Align stack to 16 bytes

    // Push return address (thread_trampoline)
    sp -= size_of::<u64>() as u64;
    *(sp as *mut u64) = super::thread_trampoline as u64;

    // Push general purpose registers (initialize to zero)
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

    sp
}

fn idle_thread() {
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
        super::yield_now();
    }
}

/// Get a mutable reference to a task by slot index
pub unsafe fn get_task_mut(slot: usize) -> Option<&'static mut Task> {
    TASKS[slot].as_mut()
}

/// Get a reference to a task by slot index
pub unsafe fn get_task(slot: usize) -> Option<&'static Task> {
    TASKS[slot].as_ref()
}

/// Get the current task slot
pub fn current_task_slot() -> Option<usize> {
    unsafe { CURRENT_TASK }
}

/// Set the current task slot
pub fn set_current_task(slot: Option<usize>) {
    unsafe {
        CURRENT_TASK = slot;
    }
}

/// Get the boot stack pointer
pub fn boot_stack() -> *mut u64 {
    unsafe { &mut BOOT_STACK as *mut u64 }
}

/// Internal state management
pub fn mark_started() {
    STARTED.store(true, Ordering::Release);
}

pub fn request_reschedule() {
    NEED_RESCHED.store(true, Ordering::Release);
}

pub fn clear_reschedule() -> bool {
    NEED_RESCHED.swap(false, Ordering::AcqRel)
}

pub fn is_started() -> bool {
    STARTED.load(Ordering::Acquire)
}
