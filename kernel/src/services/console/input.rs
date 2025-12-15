use core::hint::spin_loop;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::services::console::state;

const INPUT_QUEUE_SIZE: usize = 256;

static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
static mut INPUT_BUFFER: [u8; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
static mut INPUT_HEAD: usize = 0;
static mut INPUT_TAIL: usize = 0;

// PUBLIC API

pub fn push_input_char(byte: u8) {
    match byte {
        0x12 => {
            state::scroll_up_page();
            return;
        }
        0x13 => {
            state::scroll_down_page();
            return;
        }
        _ => {}
    }

    input_enqueue(byte);
}

pub fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
    state::write(prompt);
    read_into(buffer)
}

// INTERNAL

fn read_into(buffer: &mut [u8]) -> usize {
    let mut len = 0usize;

    loop {
        let byte = read_char_blocking();
        match byte {
            b'\n' => {
                state::write_byte(b'\n');
                break;
            }
            b'\x03' => {
                buffer[0] = b'\x03';
                state::write("^C\n");
                return 1;
            }
            b'\x08' | 0x7F => {
                if len > 0 {
                    len -= 1;
                    state::write_byte(b'\x08');
                }
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                if len < buffer.len() {
                    buffer[len] = byte;
                    len += 1;
                    state::write_byte(byte);
                }
            }
            _ => {}
        }
    }

    len
}

fn read_char_blocking() -> u8 {
    loop {
        if let Some(b) = input_dequeue() {
            return b;
        }
        x86_64::instructions::hlt();
    }
}

fn input_enqueue(byte: u8) {
    with_input_queue(|head, tail, buffer| {
        let next = (*head + 1) % INPUT_QUEUE_SIZE;
        if next != *tail {
            buffer[*head] = byte;
            *head = next;
        }
    });
}

fn input_dequeue() -> Option<u8> {
    let mut result = None;
    with_input_queue(|head, tail, buffer| {
        if *tail != *head {
            result = Some(buffer[*tail]);
            *tail = (*tail + 1) % INPUT_QUEUE_SIZE;
        }
    });
    result
}

fn with_input_queue<F>(f: F)
where
    F: FnOnce(&mut usize, &mut usize, &mut [u8; INPUT_QUEUE_SIZE]),
{
    while INPUT_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        spin_loop();
    }

    unsafe {
        f(&mut INPUT_HEAD, &mut INPUT_TAIL, &mut INPUT_BUFFER);
    }

    INPUT_LOCK.store(false, Ordering::Release);
}
