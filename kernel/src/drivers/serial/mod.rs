use core::{
    fmt::{self, Write},
    hint::spin_loop,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::services::console;
use x86_64::instructions::interrupts;

const COM1_PORT: u16 = 0x3F8;
const REG_DATA: u16 = COM1_PORT;
const REG_INTERRUPT_ENABLE: u16 = COM1_PORT + 1;
const REG_FIFO_CTRL: u16 = COM1_PORT + 2;
const REG_LINE_CTRL: u16 = COM1_PORT + 3;
const REG_MODEM_CTRL: u16 = COM1_PORT + 4;
const REG_LINE_STATUS: u16 = COM1_PORT + 5;

static SERIAL_LOCK: AtomicBool = AtomicBool::new(false);

pub fn init() {
    unsafe {
        outb(REG_INTERRUPT_ENABLE, 0x00); // disable interrupts
        outb(REG_LINE_CTRL, 0x80); // enable DLAB
        outb(REG_DATA, 0x01); // 115200 baud (divisor low); short lines keep interrupts off briefly
        outb(REG_INTERRUPT_ENABLE, 0x00); // divisor high
        outb(REG_LINE_CTRL, 0x03); // 8 bits, no parity, one stop bit
        outb(REG_FIFO_CTRL, 0xC7); // enable FIFO, clear them
        outb(REG_MODEM_CTRL, 0x0B); // IRQs enabled, RTS/DSR set
        outb(REG_INTERRUPT_ENABLE, 0x01); // enable received data available interrupt
    }
}

#[allow(dead_code)] // not called yet
pub fn write_byte(byte: u8) {
    let _guard = SerialGuard::new();
    unsafe {
        write_byte_unlocked(byte);
    }
}

pub fn write_str(s: &str) {
    let _guard = SerialGuard::new();
    unsafe {
        for b in s.bytes() {
            write_byte_unlocked(b);
        }
    }
}

pub fn logger() -> SerialLogger {
    SerialLogger {
        _guard: SerialGuard::new(),
    }
}

pub struct SerialLogger {
    _guard: SerialGuard,
}

impl Write for SerialLogger {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        unsafe {
            for b in s.bytes() {
                write_byte_unlocked(b);
            }
        }
        Ok(())
    }
}

unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") value);
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx", out("al") value, in("dx") port);
    value
}

pub fn handle_interrupt() {
    while let Some(byte) = try_read_byte() {
        console::push_input_char(byte);
    }
}

pub fn try_read_byte() -> Option<u8> {
    unsafe {
        if inb(REG_LINE_STATUS) & 0x01 != 0 {
            Some(inb(REG_DATA))
        } else {
            None
        }
    }
}

unsafe fn write_byte_unlocked(byte: u8) {
    while inb(REG_LINE_STATUS) & 0x20 == 0 {}
    outb(REG_DATA, byte);
}

/// Holds the serial port. Interrupts are off while it is held: a log line takes a few
/// milliseconds at this speed, and a task preempted in the middle of one would keep the lock
/// while the next task (perhaps with interrupts off itself) waited for it forever.
struct SerialGuard {
    interrupts_were_enabled: bool,
}

impl SerialGuard {
    fn new() -> Self {
        let interrupts_were_enabled = interrupts::are_enabled();
        interrupts::disable();
        while SERIAL_LOCK
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
        Self { interrupts_were_enabled }
    }
}

impl Drop for SerialGuard {
    fn drop(&mut self) {
        SERIAL_LOCK.store(false, Ordering::Release);
        if self.interrupts_were_enabled {
            interrupts::enable();
        }
    }
}
