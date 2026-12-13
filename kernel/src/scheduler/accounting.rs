//! How long each task has used the CPU, for `/proc/<pid>/stat`, `times` and `getrusage`.
//!
//! The processor's cycle counter is read at every task switch, because most turns are much
//! shorter than a timer tick. Cycles become ticks by comparing both counts since the start.

use core::{
    arch::x86_64::_rdtsc,
    sync::atomic::{AtomicU64, Ordering},
};

use x86_64::instructions::interrupts;

use super::{task::Task, timer, TaskState, CURRENT_TASK, TASKS};

/// The cycle counter and the tick count when the scheduler started.
static START_CYCLES: AtomicU64 = AtomicU64::new(0);
static START_TICKS: AtomicU64 = AtomicU64::new(0);
/// The cycles of all user programs, the ended ones too.
static USER_CYCLES: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    unsafe { _rdtsc() }
}

pub(super) fn start() {
    START_CYCLES.store(now(), Ordering::Relaxed);
    START_TICKS.store(timer::ticks(), Ordering::Relaxed);
}

/// `task` runs from now on.
pub(super) fn begin(task: &mut Task) {
    task.run_start = now();
}

/// Add what `task` used since `begin`, or since the last `charge`.
pub(super) fn charge(task: &mut Task) {
    let now = now();
    // A halted task waits for an interrupt; that is not CPU time.
    if !task.halted {
        let used = now.saturating_sub(task.run_start);
        task.cpu_cycles += used;
        if task.is_user_mode {
            USER_CYCLES.fetch_add(used, Ordering::Relaxed);
        }
    }
    task.run_start = now;
}

/// Wait for an interrupt with interrupts on. The time does not count as the task's CPU time.
/// Returns with interrupts on.
pub fn halt() {
    let mark = |halted: bool| unsafe {
        if let Some(task) = CURRENT_TASK.and_then(|id| TASKS[id].as_mut()) {
            charge(task);
            task.halted = halted;
        }
    };
    interrupts::disable();
    mark(true);
    interrupts::enable_and_hlt();
    interrupts::without_interrupts(|| mark(false));
}

fn to_ticks(cycles: u64) -> u64 {
    let cycles_passed = now().saturating_sub(START_CYCLES.load(Ordering::Relaxed));
    let ticks_passed = timer::ticks().saturating_sub(START_TICKS.load(Ordering::Relaxed));
    if cycles_passed == 0 {
        return 0;
    }
    (cycles as u128 * ticks_passed as u128 / cycles_passed as u128) as u64
}

fn charge_current() {
    unsafe {
        if let Some(task) = CURRENT_TASK.and_then(|id| TASKS[id].as_mut()) {
            charge(task);
        }
    }
}

/// The CPU time of process `pid` in timer ticks, and whether it could use the CPU now.
pub fn usage(pid: u16) -> Option<(u64, bool)> {
    interrupts::without_interrupts(|| unsafe {
        charge_current();
        let mut usage = None;
        for task in TASKS.iter().flatten() {
            if task.process.id().raw() == pid && task.state != TaskState::Finished {
                let runs = matches!(task.state, TaskState::Ready | TaskState::Running);
                let (cycles, any) = usage.unwrap_or((0, false));
                usage = Some((cycles + task.cpu_cycles, any || runs));
            }
        }
        usage.map(|(cycles, runs)| (to_ticks(cycles), runs))
    })
}

/// Timer ticks since the scheduler started: those spent in user programs, and the others.
pub fn user_and_idle_ticks() -> (u64, u64) {
    interrupts::without_interrupts(|| {
        charge_current();
        let passed = timer::ticks().saturating_sub(START_TICKS.load(Ordering::Relaxed));
        let user = to_ticks(USER_CYCLES.load(Ordering::Relaxed)).min(passed);
        (user, passed - user)
    })
}
