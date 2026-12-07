#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use core::ptr::{read_volatile, write_volatile};

use x86_64::registers::model_specific::Msr;

use crate::arch::x86_64::interrupts::{APIC_ERROR_VECTOR, SPURIOUS_VECTOR};

const IA32_APIC_BASE_MSR: u32 = 0x1B;
const APIC_ENABLE_BIT: u64 = 1 << 11;

const APIC_BASE: u64 = 0xFEE0_0000;

const REG_ID: u32 = 0x020;
const REG_TPR: u32 = 0x080;
const REG_EOI: u32 = 0x0B0;
const REG_SVR: u32 = 0x0F0;
const REG_ICR_LOW: u32 = 0x300;
const REG_ICR_HIGH: u32 = 0x310;
const REG_LVT_TIMER: u32 = 0x320;
const REG_LVT_ERROR: u32 = 0x370;
const REG_TIMER_INIT: u32 = 0x380;
const REG_TIMER_CURRENT: u32 = 0x390;
const REG_TIMER_DIVIDE: u32 = 0x3E0;

pub fn init() {
    unsafe {
        enable_local_apic();
        write(REG_TPR, 0);

        let mut svr = read(REG_SVR);
        svr |= 0x100; // APIC Software Enable
        svr = (svr & !0xFF) | SPURIOUS_VECTOR as u32;
        write(REG_SVR, svr);

        write(REG_LVT_ERROR, APIC_ERROR_VECTOR as u32);
    }
}

pub fn id() -> u8 {
    unsafe { (read(REG_ID) >> 24) as u8 }
}

pub fn configure_timer(vector: u8, initial_count: u32, divide: u8, periodic: bool) {
    unsafe {
        write(REG_TIMER_DIVIDE, (divide & 0x0F) as u32);
        let mut lvt = vector as u32;
        if periodic {
            lvt |= 0x0002_0000;
        }
        write(REG_LVT_TIMER, lvt);
        write(REG_TIMER_INIT, initial_count);
    }
}

/// Start the timer counting down from `initial_count` with its interrupt masked, for
/// measuring how fast it runs.
pub fn start_masked_countdown(initial_count: u32, divide: u8) {
    unsafe {
        write(REG_TIMER_DIVIDE, (divide & 0x0F) as u32);
        write(REG_LVT_TIMER, 0x0001_0000); // masked, one-shot
        write(REG_TIMER_INIT, initial_count);
    }
}

/// The timer's current count.
pub fn timer_current() -> u32 {
    unsafe { read(REG_TIMER_CURRENT) }
}

/// Stop the timer.
pub fn stop_timer() {
    unsafe {
        write(REG_TIMER_INIT, 0);
    }
}

pub fn send_ipi(apic_id: u8, vector: u8) {
    unsafe {
        write(REG_ICR_HIGH, (apic_id as u32) << 24);
        write(REG_ICR_LOW, vector as u32);
        wait_for_ipi();
    }
}

pub fn broadcast_ipi(vector: u8) {
    unsafe {
        // shorthand: all including self (0b11)
        write(
            REG_ICR_LOW,
            (vector as u32) | (0b11 << 18), // destination shorthand bits
        );
        wait_for_ipi();
    }
}

fn wait_for_ipi() {
    unsafe { while read(REG_ICR_LOW) & (1 << 12) != 0 {} }
}

pub fn eoi() {
    unsafe {
        write(REG_EOI, 0);
    }
}

unsafe fn read(offset: u32) -> u32 {
    read_volatile((APIC_BASE + offset as u64) as *const u32)
}

unsafe fn write(offset: u32, val: u32) {
    write_volatile((APIC_BASE + offset as u64) as *mut u32, val);
}

unsafe fn enable_local_apic() {
    let mut msr = Msr::new(IA32_APIC_BASE_MSR);
    let mut value = msr.read();
    value |= APIC_ENABLE_BIT;
    msr.write(value);
}
