#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use core::ptr::{read_volatile, write_volatile};

use crate::arch::x86_64::{
    apic::local_apic,
    interrupts::{KEYBOARD_VECTOR, MOUSE_VECTOR, SERIAL_VECTOR},
};

const IOAPIC_BASE: u64 = 0xFEC0_0000;
const REG_SELECT: u64 = IOAPIC_BASE;
const REG_WINDOW: u64 = IOAPIC_BASE + 0x10;
const REG_REDIR_TABLE: u32 = 0x10;

fn read(reg: u32) -> u32 {
    unsafe {
        write_volatile(REG_SELECT as *mut u32, reg);
        read_volatile(REG_WINDOW as *const u32)
    }
}

fn write(reg: u32, value: u32) {
    unsafe {
        write_volatile(REG_SELECT as *mut u32, reg);
        write_volatile(REG_WINDOW as *mut u32, value);
    }
}

fn read_redirection(index: u8) -> u64 {
    let reg = REG_REDIR_TABLE + (index as u32 * 2);
    let low = read(reg) as u64;
    let high = read(reg + 1) as u64;
    (high << 32) | low
}

fn write_redirection(index: u8, value: u64) {
    let low = value as u32;
    let high = (value >> 32) as u32;
    let reg = REG_REDIR_TABLE + (index as u32 * 2);
    write(reg, low);
    write(reg + 1, high);
}

pub fn init() {
    let dest = local_apic::id() as u64;
    // Keyboard (IRQ1) routed to APIC keyboard vector
    route_irq(1, KEYBOARD_VECTOR, dest, false);
    // Serial (IRQ4) routed to serial vector
    route_irq(4, SERIAL_VECTOR, dest, false);
    // Mouse (IRQ12)
    route_irq(12, MOUSE_VECTOR, dest, false);
}

pub fn mask_irq(irq: u8) {
    let mut entry = read_redirection(irq);
    entry |= 1 << 16;
    write_redirection(irq, entry);
}

pub fn route_irq(irq: u8, vector: u8, dest_apic_id: u64, level_triggered: bool) {
    let mut entry = vector as u64;
    if level_triggered {
        entry |= 1 << 15;
        entry |= 1 << 13; // level-triggered, active low
    }
    entry |= (dest_apic_id & 0xFF) << 56;
    // unmask
    entry &= !(1 << 16);
    write_redirection(irq, entry);
}
