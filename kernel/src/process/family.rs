//! Who started which program, and how the programs ended.
//!
//! Every user program has a parent: the process that started it (the shell, which runs as the
//! kernel process, or another program through `spawn`). When a program ends, its exit code is
//! kept until its parent asks for it with `wait` (`waitpid` in C), as on Linux.
//!
//! The running programs and the ended ones are in one table under one lock, so a parent that
//! looks never misses a child between "running" and "ended".

use alloc::{string::String, vec::Vec};

use super::{scheduler, ProcessId};
use crate::sync::IrqMutex;

/// A program that is running.
struct Running {
    pid: u16,
    parent: u16,
    /// Its `argv[0]`.
    name: String,
    /// The folder it started in.
    cwd: String,
}

/// A program that ended and that its parent has not waited for yet.
struct Ended {
    pid: u16,
    parent: u16,
    code: i32,
}

struct Family {
    running: Vec<Running>,
    ended: Vec<Ended>,
}

/// Ended programs nobody waits for are dropped, oldest first, past this many.
const MAX_ENDED: usize = 32;

/// Programs that are to end, with their exit code (see `request_kill`).
static KILLS: IrqMutex<Vec<(u16, i32)>> = IrqMutex::new(Vec::new());

static FAMILY: IrqMutex<Family> = IrqMutex::new(Family {
    running: Vec::new(),
    ended: Vec::new(),
});

/// Note a program that was just made.
pub(super) fn started(pid: u16, parent: u16, name: &str, cwd: &str) {
    FAMILY.lock().running.push(Running {
        pid,
        parent,
        name: String::from(name),
        cwd: String::from(cwd),
    });
}

/// Note that a program ended with `code`, for its parent's `wait`.
pub(super) fn ended(pid: u16, code: i32) {
    KILLS.lock().retain(|(id, _)| *id != pid);
    let mut family = FAMILY.lock();
    let Some(index) = family.running.iter().position(|r| r.pid == pid) else {
        return;
    };
    let running = family.running.remove(index);
    if family.ended.len() == MAX_ENDED {
        family.ended.remove(0);
    }
    family.ended.push(Ended {
        pid,
        parent: running.parent,
        code,
    });
}

/// A running program's name (`argv[0]`) and the folder it started in, for `/proc` and for the
/// C programs' current folder.
/// The process that started `pid`, while `pid` runs.
pub fn parent(pid: u16) -> Option<u16> {
    FAMILY
        .lock()
        .running
        .iter()
        .find(|r| r.pid == pid)
        .map(|r| r.parent)
}

/// How many user programs are running.
pub fn running_count() -> usize {
    FAMILY.lock().running.len()
}

pub fn details(pid: u16) -> Option<(String, String)> {
    FAMILY
        .lock()
        .running
        .iter()
        .find(|r| r.pid == pid)
        .map(|r| (r.name.clone(), r.cwd.clone()))
}

/// Ask for program `pid` to end with exit code `code`. It ends itself, in `end_if_killed`,
/// because only it can let go of what it holds. False if no such program runs.
pub fn request_kill(pid: u16, code: i32) -> bool {
    if details(pid).is_none() {
        return false;
    }
    let mut kills = KILLS.lock();
    if !kills.iter().any(|(id, _)| *id == pid) {
        kills.push((pid, code));
    }
    true
}

/// End the current process if something asked for that. Called where a program can stop: when
/// a timer tick interrupts its own code, and after each wait in a system call.
pub fn end_if_killed() {
    if KILLS.lock().is_empty() {
        return;
    }
    let pid = super::get_current_pid();
    let code = KILLS
        .lock()
        .iter()
        .find(|(id, _)| Some(*id) == pid)
        .map(|(_, code)| *code);
    if let Some(code) = code {
        super::process_exit(code);
    }
}

/// Why a `wait` cannot wait.
pub enum WaitError {
    /// The caller has no such child, running or ended.
    NoChild,
}

/// Wait for a child of `parent` to end: the child `pid`, or any child if `pid` is None.
/// Returns its id and exit code. With `block` false, returns `Ok(None)` at once if the child
/// is still running.
///
/// Called from a system call, so it sleeps a timer tick at a time while it waits: other tasks
/// run, the child among them.
pub fn wait_child(
    parent: u16,
    pid: Option<u16>,
    block: bool,
) -> Result<Option<(u16, i32)>, WaitError> {
    let wanted = |child: u16, child_parent: u16| {
        child_parent == parent && pid.is_none_or(|pid| pid == child)
    };
    loop {
        {
            let mut family = FAMILY.lock();
            if let Some(index) = family.ended.iter().position(|e| wanted(e.pid, e.parent)) {
                let ended = family.ended.remove(index);
                return Ok(Some((ended.pid, ended.code)));
            }
            if !family.running.iter().any(|r| wanted(r.pid, r.parent)) {
                return Err(WaitError::NoChild);
            }
        }
        if !block {
            return Ok(None);
        }
        scheduler::sleep(1);
    }
}

/// Block the calling kernel thread (the shell) until the program has ended, and return its
/// exit code. Other threads keep running while it waits; when none of them can run, the idle
/// task halts the CPU.
pub fn wait(id: ProcessId) -> Option<i32> {
    loop {
        {
            let mut family = FAMILY.lock();
            if let Some(index) = family.ended.iter().position(|e| e.pid == id.raw()) {
                return Some(family.ended.remove(index).code);
            }
            if !family.running.iter().any(|r| r.pid == id.raw()) {
                return None;
            }
        }
        scheduler::yield_now();
    }
}
