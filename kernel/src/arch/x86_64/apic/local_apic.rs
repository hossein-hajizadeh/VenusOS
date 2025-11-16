use core::ptr::{read_volatile, write_volatile};

use x86_64::registers::model_specific::Msr;

const IA32_APIC_BASE_MSR: u32 = 0x1B;
const APIC_ENABLE_BIT: u64 = 1 << 11;

const APIC_BASE: u64 = 0xFEE0_0000;

const REG_EOI: u32 = 0x0B0;
const REG_SVR: u32 = 0x0F0;
const REG_LVT_TIMER: u32 = 0x320;
const REG_TIMER_INIT: u32 = 0x380;
const REG_TIMER_DIVIDE: u32 = 0x3E0;

unsafe fn read(offset: u32) -> u32 {
    read_volatile((APIC_BASE + offset as u64) as *const u32)
}

unsafe fn write(offset: u32, val: u32) {
    write_volatile((APIC_BASE + offset as u64) as *mut u32, val);
}

pub fn init() {
    unsafe {
        enable_local_apic();
        // فعال کردن APIC و تنظیم بردار اسپوریوس روی 0xFF
        let mut svr = read(REG_SVR);
        svr |= 0x100; // APIC Software Enable
        svr = (svr & !0xFF) | 0xFF;
        write(REG_SVR, svr);
    }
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

pub fn eoi() {
    unsafe {
        write(REG_EOI, 0);
    }
}

unsafe fn enable_local_apic() {
    let mut msr = Msr::new(IA32_APIC_BASE_MSR);
    let mut value = msr.read();
    value |= APIC_ENABLE_BIT;
    msr.write(value);
}
