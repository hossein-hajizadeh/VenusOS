use core::fmt::{self, Write};

use crate::kernel_core::console;

const COM1_PORT: u16 = 0x3F8;
const REG_DATA: u16 = COM1_PORT;
const REG_INTERRUPT_ENABLE: u16 = COM1_PORT + 1;
const REG_FIFO_CTRL: u16 = COM1_PORT + 2;
const REG_LINE_CTRL: u16 = COM1_PORT + 3;
const REG_MODEM_CTRL: u16 = COM1_PORT + 4;
const REG_LINE_STATUS: u16 = COM1_PORT + 5;

pub fn init() {
    unsafe {
        outb(REG_INTERRUPT_ENABLE, 0x00); // disable interrupts
        outb(REG_LINE_CTRL, 0x80); // enable DLAB
        outb(REG_DATA, 0x03); // 38400 baud (divisor low)
        outb(REG_INTERRUPT_ENABLE, 0x00); // divisor high
        outb(REG_LINE_CTRL, 0x03); // 8 bits, no parity, one stop bit
        outb(REG_FIFO_CTRL, 0xC7); // enable FIFO, clear them
        outb(REG_MODEM_CTRL, 0x0B); // IRQs enabled, RTS/DSR set
        outb(REG_INTERRUPT_ENABLE, 0x01); // enable received data available interrupt
    }
}

pub fn write_byte(byte: u8) {
    unsafe {
        while inb(REG_LINE_STATUS) & 0x20 == 0 {}
        outb(REG_DATA, byte);
    }
}

pub fn write_str(s: &str) {
    for b in s.bytes() {
        write_byte(b);
    }
}

pub fn logger() -> SerialLogger {
    SerialLogger
}

pub struct SerialLogger;

impl Write for SerialLogger {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_str(s);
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
