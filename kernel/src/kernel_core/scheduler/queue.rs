//! Ready queue management module for the VenusOS scheduler

use crate::kernel_core::scheduler::MAX_TASKS;

const QUEUE_CAPACITY: usize = MAX_TASKS;

pub struct ReadyQueue {
    buffer: [usize; QUEUE_CAPACITY],
    head: usize,
    tail: usize,
    len: usize,
}

impl ReadyQueue {
    pub const fn new() -> Self {
        Self {
            buffer: [0; QUEUE_CAPACITY],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, id: usize) {
        if self.len == QUEUE_CAPACITY {
            return;
        }
        self.buffer[self.tail] = id;
        self.tail = (self.tail + 1) % QUEUE_CAPACITY;
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let id = self.buffer[self.head];
        self.head = (self.head + 1) % QUEUE_CAPACITY;
        self.len -= 1;
        Some(id)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn capacity(&self) -> usize {
        QUEUE_CAPACITY
    }
}

impl Default for ReadyQueue {
    fn default() -> Self {
        Self::new()
    }
}
