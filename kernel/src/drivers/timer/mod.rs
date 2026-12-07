use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use crate::arch::x86_64::{apic::local_apic, interrupts::APIC_TIMER_VECTOR};

const TIMER_DIVISOR: u8 = 0x3; // تقسیم بر 16
const DEFAULT_INITIAL_COUNT: u32 = 20_000_000;
#[allow(dead_code)] // not called yet
const TICK_PERIOD_NS: u64 = 1_000_000; // تقریبی 1 میلی‌ثانیه

static TICKS: AtomicU64 = AtomicU64::new(0);

pub fn init() {
    local_apic::configure_timer(
        APIC_TIMER_VECTOR,
        DEFAULT_INITIAL_COUNT,
        TIMER_DIVISOR,
        true,
    );
}

pub fn handle_interrupt() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    crate::kernel_core::scheduler::tick();
    local_apic::eoi();
    crate::kernel_core::scheduler::preempt();
}

#[allow(dead_code)] // not called yet
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

#[allow(dead_code)] // not called yet
pub fn monotonic_time() -> Duration {
    let nanos = ticks().saturating_mul(TICK_PERIOD_NS);
    Duration::from_nanos(nanos)
}
