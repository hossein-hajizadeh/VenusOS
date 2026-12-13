const MAX_TASKS: usize = 8;

pub struct ReadyQueue {
    buffer: [usize; MAX_TASKS],
    head: usize,
    tail: usize,
    len: usize,
}

impl ReadyQueue {
    pub const fn new() -> Self {
        Self {
            buffer: [0; MAX_TASKS],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, id: usize) {
        if self.len == MAX_TASKS {
            return;
        }
        self.buffer[self.tail] = id;
        self.tail = (self.tail + 1) % MAX_TASKS;
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let id = self.buffer[self.head];
        self.head = (self.head + 1) % MAX_TASKS;
        self.len -= 1;
        Some(id)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}
