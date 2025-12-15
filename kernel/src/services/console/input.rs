use alloc::string::String;
use core::{
    hint::spin_loop,
    sync::atomic::{AtomicBool, Ordering},
};
use x86_64::instructions::interrupts;

use super::state;

const INPUT_QUEUE_SIZE: usize = 256;

static INPUT_LOCK: AtomicBool = AtomicBool::new(false);
static mut INPUT_BUFFER: [u8; INPUT_QUEUE_SIZE] = [0; INPUT_QUEUE_SIZE];
static mut INPUT_HEAD: usize = 0;
static mut INPUT_TAIL: usize = 0;

pub(super) fn read_line(prompt: &str, buffer: &mut [u8]) -> usize {
    state::write(prompt);
    read_into(buffer)
}

#[allow(dead_code)]
pub(super) fn read_line_owned(prompt: &str) -> String {
    state::write(prompt);
    let mut buf = String::new();
    loop {
        let byte = read_input_char_blocking();
        match byte {
            b'\n' => {
                state::write_byte(b'\n');
                break;
            }
            b'\x08' | 0x7F => {
                if buf.pop().is_some() {
                    state::write_byte(b'\x08');
                }
            }
            byte if byte.is_ascii() && !byte.is_ascii_control() => {
                buf.push(byte as char);
                state::write_byte(byte);
            }
            _ => {}
        }
    }
    buf
}

pub fn push_input_char(byte: u8) {
    let normalized = normalize_byte(byte);

    // Handle special scroll keys (page scroll only)
    match normalized {
        0x12 => {
            // Page Up - scroll page up
            if let Some(console) = super::service::service_handle() {
                let message = crate::kernel_core::ipc::ServiceMessage::new(12);
                let _ = console.call(message); // ScrollPageUp opcode
            }
            return;
        }
        0x13 => {
            // Page Down - scroll page down
            if let Some(console) = super::service::service_handle() {
                let message = crate::kernel_core::ipc::ServiceMessage::new(13);
                let _ = console.call(message); // ScrollPageDown opcode
            }
            return;
        }
        _ => {}
    }

    input_enqueue(normalized);
}

fn read_input_char_blocking() -> u8 {
    loop {
        if let Some(byte) = input_dequeue() {
            return byte;
        }
        // Use HLT instruction for better power efficiency and compatibility
        x86_64::instructions::hlt();
    }
}

fn read_into(buffer: &mut [u8]) -> usize {
    let mut len = 0usize;
    loop {
        let byte = read_input_char_blocking();
        match byte {
            b'\n' => {
                state::write_byte(b'\n');
                break;
            }
            b'\x03' => {
                // ETX (Ctrl+C)
                // Special handling for Ctrl+C - clear buffer and return
                buffer[0] = byte;
                len = 1;
                state::write_byte(b'^');
                state::write_byte(b'C');
                state::write_byte(b'\n');
                break;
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

const fn normalize_byte(byte: u8) -> u8 {
    match byte {
        b'\r' => b'\n',
        _ => byte,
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
