//! Pipes: a buffer of bytes that one side writes and the other reads, in order. The shell
//! joins programs with them (`fs ls | grep txt`): the first program's output becomes the
//! second one's input while both run.
//!
//! A pipe counts its readers and writers (file descriptors, or the shell holding it while it
//! starts the programs). Reading an empty pipe waits until something is written, or returns 0
//! (the end of the input) once no writer is left. Writing to a full pipe waits until the reader
//! takes some; with no reader left, the write fails (Linux's "broken pipe"). A pipe is gone
//! when nobody reads or writes it any more.

use alloc::{collections::VecDeque, vec::Vec};

use crate::{kernel_core::scheduler, libs::utils::IrqMutex};

/// How much a pipe between two programs holds before the writer waits (as on Linux).
pub const PIPE_CAPACITY: usize = 64 * 1024;
/// The capacity of a pipe that never makes its writer wait.
pub const UNBOUNDED: usize = usize::MAX;

/// A pipe, by its number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PipeId(usize);

/// Writing failed: nobody reads the pipe any more.
#[derive(Debug)]
pub struct BrokenPipe;

struct Pipe {
    data: VecDeque<u8>,
    /// How many bytes it holds before a writer waits; `usize::MAX` for no limit.
    capacity: usize,
    readers: usize,
    writers: usize,
}

static PIPES: IrqMutex<Vec<Option<Pipe>>> = IrqMutex::new(Vec::new());

/// A new, empty pipe with no reader or writer yet; whoever makes it adds them.
pub fn create(capacity: usize) -> PipeId {
    let pipe = Pipe {
        data: VecDeque::new(),
        capacity,
        readers: 0,
        writers: 0,
    };
    let mut pipes = PIPES.lock();
    match pipes.iter().position(Option::is_none) {
        Some(index) => {
            pipes[index] = Some(pipe);
            PipeId(index)
        }
        None => {
            pipes.push(Some(pipe));
            PipeId(pipes.len() - 1)
        }
    }
}

fn with_pipe<R>(id: PipeId, f: impl FnOnce(&mut Pipe) -> R) -> Option<R> {
    PIPES.lock().get_mut(id.0).and_then(Option::as_mut).map(f)
}

/// One more reader or writer.
pub fn open(id: PipeId, writer: bool) {
    with_pipe(id, |pipe| {
        if writer {
            pipe.writers += 1;
        } else {
            pipe.readers += 1;
        }
    });
}

/// One reader or writer fewer; the pipe goes when none is left.
pub fn close(id: PipeId, writer: bool) {
    let mut pipes = PIPES.lock();
    let Some(slot) = pipes.get_mut(id.0) else {
        return;
    };
    if let Some(pipe) = slot {
        if writer {
            pipe.writers = pipe.writers.saturating_sub(1);
        } else {
            pipe.readers = pipe.readers.saturating_sub(1);
        }
        if pipe.readers == 0 && pipe.writers == 0 {
            *slot = None;
        }
    }
}

/// Read into `out`, waiting while the pipe is empty and someone may still write. Returns how
/// many bytes; 0 means the end (empty, and no writer left).
pub fn read(id: PipeId, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    loop {
        let taken = with_pipe(id, |pipe| {
            if pipe.data.is_empty() {
                return (pipe.writers == 0).then_some(0);
            }
            let n = out.len().min(pipe.data.len());
            for (byte, slot) in pipe.data.drain(..n).zip(out.iter_mut()) {
                *slot = byte;
            }
            Some(n)
        });
        match taken {
            Some(Some(n)) => return n,
            Some(None) => scheduler::sleep(1),
            None => return 0,
        }
    }
}

/// Write all of `data`, waiting while the pipe is full.
pub fn write(id: PipeId, data: &[u8]) -> Result<(), BrokenPipe> {
    let mut done = 0;
    while done < data.len() {
        let wrote = with_pipe(id, |pipe| {
            if pipe.readers == 0 {
                return Err(BrokenPipe);
            }
            let room = pipe.capacity.saturating_sub(pipe.data.len());
            let n = room.min(data.len() - done);
            pipe.data.extend(&data[done..done + n]);
            Ok(n)
        })
        .unwrap_or(Err(BrokenPipe))?;
        done += wrote;
        if done < data.len() {
            scheduler::sleep(1);
        }
    }
    Ok(())
}

/// What a pipe can do now without waiting, for `poll` and `select`.
pub struct Readiness {
    /// Holds bytes to read.
    pub has_data: bool,
    /// Has room for at least one more byte.
    pub has_room: bool,
    /// Someone may still write: an empty pipe with no writer is at its end.
    pub has_writer: bool,
    /// Someone still reads: writing to a pipe with no reader fails.
    pub has_reader: bool,
}

/// How pipe `id` stands now; `None` if it is gone.
pub fn readiness(id: PipeId) -> Option<Readiness> {
    with_pipe(id, |pipe| Readiness {
        has_data: !pipe.data.is_empty(),
        has_room: pipe.data.len() < pipe.capacity,
        has_writer: pipe.writers > 0,
        has_reader: pipe.readers > 0,
    })
}
