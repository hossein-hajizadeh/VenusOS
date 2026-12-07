//! The PS/2 (8042) controller that the keyboard and the mouse share.
//!
//! Both devices deliver their bytes through the same data port 0x60; bit 5 of the status
//! register says whether the waiting byte came from the mouse. The keyboard (IRQ 1) and mouse
//! (IRQ 12) interrupts are edge-triggered: the controller raises the next one only after the
//! waiting byte has been read. So whichever interrupt arrives, read every waiting byte and hand
//! each one to the device it belongs to. Reading a mouse byte as a key, or leaving a byte
//! behind, makes both devices go silent.

use x86_64::instructions::port::Port;

use super::{keyboard, mouse};

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;

const STATUS_OUTPUT_FULL: u8 = 0x01;
const STATUS_FROM_MOUSE: u8 = 0x20;

/// Called from both the keyboard and the mouse interrupt handler.
pub fn handle_interrupt() {
    let mut status_port = Port::<u8>::new(STATUS_PORT);
    let mut data_port = Port::<u8>::new(DATA_PORT);
    // A bound, so a broken controller that always reports data cannot lock up the CPU.
    for _ in 0..32 {
        let status = unsafe { status_port.read() };
        if status & STATUS_OUTPUT_FULL == 0 {
            break;
        }
        let byte = unsafe { data_port.read() };
        if status & STATUS_FROM_MOUSE != 0 {
            mouse::handle_byte(byte);
        } else {
            keyboard::handle_byte(byte);
        }
    }
}
