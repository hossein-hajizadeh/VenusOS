use core::fmt::{self, Write};

const COM1_PORT: u16 = 0x3F8;

pub fn init() {
    unsafe {
        outb(COM1_PORT + 1, 0x00); // disable interrupts
        outb(COM1_PORT + 3, 0x80); // enable DLAB
        outb(COM1_PORT + 0, 0x03); // 38400 baud (divisor low)
        outb(COM1_PORT + 1, 0x00); // divisor high
        outb(COM1_PORT + 3, 0x03); // 8 bits, no parity, one stop bit
        outb(COM1_PORT + 2, 0xC7); // enable FIFO, clear them
        outb(COM1_PORT + 4, 0x0B); // IRQs enabled, RTS/DSR set
    }
}

pub fn write_byte(byte: u8) {
    unsafe {
        while inb(COM1_PORT + 5) & 0x20 == 0 {}
        outb(COM1_PORT, byte);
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
