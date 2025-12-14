#[macro_use]
use crate::trace_info;

use alloc::format;
use alloc::string::String;

use core::{
    mem::size_of,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use x86_64::{
    instructions::{hlt, interrupts},
    registers::control::Cr3,
};

use crate::kernel_core::process::{self, AddressSpace, ProcessHandle};

const MAX_TASKS: usize = 8;
const STACK_SIZE: usize = 0x4000;

static TICKS: AtomicU64 = AtomicU64::new(0);
static NEED_RESCHED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

type Stack = [u8; STACK_SIZE];

pub type ThreadFn = fn();

static mut TASKS: [Option<Task>; MAX_TASKS] = [None; MAX_TASKS];
static mut STACKS: [Stack; MAX_TASKS] = [[0; STACK_SIZE]; MAX_TASKS];
static mut READY_QUEUE: ReadyQueue = ReadyQueue::new();
static mut CURRENT_TASK: Option<usize> = None;
static mut BOOT_STACK: u64 = 0;
static INIT_DONE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskState {
    Ready,
    Running,
    Blocked,
    Finished,
}

#[derive(Clone, Copy)]
struct Task {
    id: usize,
    stack_ptr: u64,
    entry: ThreadFn,
    state: TaskState,
    wake_tick: Option<u64>,
    process: ProcessHandle,
    is_user_mode: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskId(pub usize);

#[derive(Debug)]
pub enum SpawnError {
    NoSlots,
}

pub fn init() {
    if INIT_DONE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        interrupts::without_interrupts(|| {
            spawn_idle().expect("failed to create idle task");
        });
    }
}

pub fn spawn(entry: ThreadFn) -> Result<TaskId, SpawnError> {
    spawn_in(entry, process::kernel_process())
}

pub fn spawn_in(entry: ThreadFn, process_handle: ProcessHandle) -> Result<TaskId, SpawnError> {
    interrupts::without_interrupts(|| spawn_task(entry, process_handle))
}

pub fn start() -> ! {
    STARTED.store(true, Ordering::Release);
    interrupts::without_interrupts(|| unsafe {
        if READY_QUEUE.is_empty() {
            panic!("scheduler: no tasks to run");
        }
        let Some(next_id) = READY_QUEUE.pop() else {
            panic!("scheduler: empty ready queue");
        };
        switch_to(None, next_id);
    });
    unreachable!("scheduler::start returned");
}

pub fn yield_now() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    schedule(true);
}

pub fn maybe_yield() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    if NEED_RESCHED.swap(false, Ordering::AcqRel) {
        schedule(true);
    }
}

pub fn block_current() {
    block_current_internal(None);
}

pub fn sleep(delay_ticks: u64) {
    let wake_at = ticks().saturating_add(delay_ticks);
    block_current_internal(Some(wake_at));
}

pub fn wake(task_id: TaskId) -> bool {
    let mut woke = false;
    interrupts::without_interrupts(|| unsafe {
        let idx = task_id.0;
        if let Some(task) = TASKS[idx].as_mut() {
            if matches!(task.state, TaskState::Blocked) {
                task.state = TaskState::Ready;
                task.wake_tick = None;
                READY_QUEUE.push(idx);
                NEED_RESCHED.store(true, Ordering::Release);
                woke = true;
            }
        }
    });
    woke
}

pub fn preempt() {
    if !STARTED.load(Ordering::Acquire) {
        return;
    }
    if !NEED_RESCHED.swap(false, Ordering::AcqRel) {
        return;
    }
    unsafe {
        schedule_impl(true, false, true);
    }
}

fn block_current_internal(wake_at: Option<u64>) {
    let were_enabled = interrupts::are_enabled();
    interrupts::disable();
    unsafe {
        if let Some(id) = CURRENT_TASK {
            if let Some(task) = TASKS[id].as_mut() {
                task.state = TaskState::Blocked;
                task.wake_tick = wake_at;
            }
        }
    }
    if were_enabled {
        interrupts::enable();
    }
    schedule(false);
}

pub fn tick() {
    let now = TICKS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if STARTED.load(Ordering::Acquire) {
        unsafe {
            wake_expired_tasks(now);
        }
        NEED_RESCHED.store(true, Ordering::Release);
    }
}

pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

fn schedule(requeue_current: bool) {
    let were_enabled = interrupts::are_enabled();
    unsafe {
        schedule_impl(requeue_current, were_enabled, false);
    }
}

unsafe fn schedule_impl(requeue_current: bool, were_enabled: bool, from_interrupt: bool) {
    interrupts::disable();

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
                interrupts::enable();
            } else {
                interrupts::disable();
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

unsafe fn wake_expired_tasks(now: u64) {
    for (idx, slot) in TASKS.iter_mut().enumerate() {
        if let Some(task) = slot {
            if task.state == TaskState::Blocked {
                if let Some(deadline) = task.wake_tick {
                    if deadline <= now {
                        task.state = TaskState::Ready;
                        task.wake_tick = None;
                        READY_QUEUE.push(idx);
                        NEED_RESCHED.store(true, Ordering::Release);
                    }
                }
            }
        }
    }
}

fn spawn_task(entry: ThreadFn, process_handle: ProcessHandle) -> Result<TaskId, SpawnError> {
    let slot = allocate_slot().ok_or(SpawnError::NoSlots)?;
    let stack_ptr = unsafe { prepare_stack(slot) };

    let task = Task {
        id: slot,
        stack_ptr,
        entry,
        state: TaskState::Ready,
        wake_tick: None,
        process: process_handle,
        is_user_mode: false,
    };
    unsafe {
        TASKS[slot] = Some(task);
        READY_QUEUE.push(slot);
        if STARTED.load(Ordering::Acquire) {
            NEED_RESCHED.store(true, Ordering::Release);
        }
    }
    Ok(TaskId(slot))
}

fn spawn_idle() -> Result<TaskId, SpawnError> {
    spawn_task(idle_thread, process::kernel_process())
}

fn idle_thread() {
    loop {
        hlt();
        yield_now();
    }
}

fn allocate_slot() -> Option<usize> {
    for idx in 0..MAX_TASKS {
        if unsafe { TASKS[idx].is_none() } {
            return Some(idx);
        }
    }
    None
}

unsafe fn prepare_stack(slot: usize) -> u64 {
    let stack = &mut STACKS[slot];
    let mut sp = stack.as_ptr() as u64 + STACK_SIZE as u64;
    sp &= !0xF;

    sp -= size_of::<u64>() as u64;
    *(sp as *mut u64) = thread_trampoline as u64;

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

unsafe fn switch_to(prev: Option<usize>, next: usize) {
    let next_stack = {
        let task = TASKS[next].as_mut().expect("next task missing");
        let space = task.process.address_space();
        activate_address_space(space);
        task.state = TaskState::Running;
        task.wake_tick = None;
        task.stack_ptr
    };

    let prev_storage: *mut u64 = match prev {
        Some(id) => TASKS[id]
            .as_mut()
            .map(|task| &mut task.stack_ptr as *mut u64)
            .expect("current task missing"),
        None => &mut BOOT_STACK as *mut u64,
    };

    CURRENT_TASK = Some(next);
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
    let entry = interrupts::without_interrupts(|| unsafe {
        let current = CURRENT_TASK.expect("no current task");
        TASKS[current]
            .as_ref()
            .map(|t| t.entry)
            .expect("task missing entry")
    });

    interrupts::enable();
    entry();
    finish_current();
}

pub fn finish_current() -> ! {
    interrupts::without_interrupts(|| unsafe {
        if let Some(id) = CURRENT_TASK {
            if let Some(task) = TASKS[id].as_mut() {
                task.state = TaskState::Finished;
            }
        }
        schedule(false);
    });

    loop {
        hlt();
    }
}

/// Kill a task by process ID
pub fn kill_task_by_pid(pid: u16) {
    interrupts::without_interrupts(|| unsafe {
        for (idx, slot) in TASKS.iter_mut().enumerate() {
            if let Some(task) = slot {
                if task.process.id().raw() == pid {
                    if task.state != TaskState::Finished {
                        task.state = TaskState::Finished;
                        trace_info!("[SCHEDULER] Task {} (PID: {}) marked as finished", idx, pid);
                    }
                    break;
                }
            }
        }
    });
}

/// Get all active tasks for debugging
pub fn get_all_tasks() -> alloc::vec::Vec<TaskInfo> {
    let mut tasks = alloc::vec::Vec::new();

    interrupts::without_interrupts(|| unsafe {
        for (idx, slot) in TASKS.iter().enumerate() {
            if let Some(task) = slot {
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

/// Task information for debugging
#[derive(Clone, Copy)]
pub struct TaskInfo {
    pub task_id: usize,
    pub pid: u16,
    pub state_ptr: *const TaskState,
    pub is_user_mode: bool,
    pub entry_fn: usize,
}

struct ReadyQueue {
    buffer: [usize; MAX_TASKS],
    head: usize,
    tail: usize,
    len: usize,
}

impl ReadyQueue {
    const fn new() -> Self {
        Self {
            buffer: [0; MAX_TASKS],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    fn push(&mut self, id: usize) {
        if self.len == MAX_TASKS {
            return;
        }
        self.buffer[self.tail] = id;
        self.tail = (self.tail + 1) % MAX_TASKS;
        self.len += 1;
    }

    fn pop(&mut self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let id = self.buffer[self.head];
        self.head = (self.head + 1) % MAX_TASKS;
        self.len -= 1;
        Some(id)
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }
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
