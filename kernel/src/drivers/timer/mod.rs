use crate::arch::x86_64::{apic::local_apic, interrupts::APIC_TIMER_VECTOR};

const TIMER_DIVISOR: u8 = 0x3; // تقسیم بر 16
const DEFAULT_INITIAL_COUNT: u32 = 20_000_000;

pub fn init() {
    local_apic::configure_timer(
        APIC_TIMER_VECTOR,
        DEFAULT_INITIAL_COUNT,
        TIMER_DIVISOR,
        true,
    );
}

pub fn handle_interrupt() {
    crate::kernel_core::scheduler::tick();
    local_apic::eoi();
}
