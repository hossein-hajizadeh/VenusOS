//! Catching what one task writes: the shell sends the output of its own commands (`fs ls`,
//! `echo`) through a pipe, to a file or to the next program, when the command line has `>`,
//! `>>` or `|`. While a task has a capture, the text its `ConsoleClient` writes goes into the
//! pipe instead of onto the screen; other tasks still write to the screen.

use alloc::vec::Vec;

use crate::{
    kernel_core::{
        pipe::{self, PipeId},
        scheduler,
    },
    libs::utils::IrqMutex,
};

/// The captures in force: the task, and the pipe its text goes into. A task can have several
/// (a script whose output goes to a file runs a command whose output goes to a pipe); the last
/// one counts.
static CAPTURES: IrqMutex<Vec<(usize, PipeId)>> = IrqMutex::new(Vec::new());

/// From now on, what this task writes goes into `pipe`.
pub fn begin(pipe: PipeId) {
    if let Some(task) = scheduler::current_task_id() {
        CAPTURES.lock().push((task, pipe));
    }
}

/// Undo this task's last `begin`.
pub fn end() {
    let Some(task) = scheduler::current_task_id() else {
        return;
    };
    let mut captures = CAPTURES.lock();
    if let Some(index) = captures.iter().rposition(|&(t, _)| t == task) {
        captures.remove(index);
    }
}

/// The pipe this task's text goes into, if any.
pub fn current() -> Option<PipeId> {
    let task = scheduler::current_task_id()?;
    CAPTURES
        .lock()
        .iter()
        .rev()
        .find(|&&(t, _)| t == task)
        .map(|&(_, pipe)| pipe)
}

/// Put `text` into this task's capture; false if it has none (the text is for the screen).
pub(super) fn write(text: &str) -> bool {
    match current() {
        Some(id) => {
            // The shell itself reads the pipe, so it is never broken while the capture lasts.
            let _ = pipe::write(id, text.as_bytes());
            true
        }
        None => false,
    }
}
