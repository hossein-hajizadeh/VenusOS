//! The scheduler tick, from the local APIC timer.
//!
//! The APIC timer counts at the bus clock, which is different on every machine (1 GHz in QEMU,
//! something else in VMware or on real hardware). So at boot we measure it against the PIT,
//! whose clock is always 1 193 182 Hz, and set the count that gives a 10 ms tick.

use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use x86_64::instructions::{interrupts, port::Port};

use crate::arch::x86_64::{apic::local_apic, interrupts::APIC_TIMER_VECTOR};
use crate::trace_info;

const TIMER_DIVISOR: u8 = 0x3; // divide by 16
/// The length of one tick. `sleep` and the clocks of the C programs count in these steps.
pub const TICK_MS: u32 = 10;
const TICK_PERIOD_NS: u64 = TICK_MS as u64 * 1_000_000;
/// Used if the measurement fails. It was the fixed value before the timer was measured.
const FALLBACK_INITIAL_COUNT: u32 = 20_000_000;

const PIT_HZ: u32 = 1_193_182;
const PIT_CHANNEL2: u16 = 0x42;
const PIT_COMMAND: u16 = 0x43;
/// Port 0x61: bit 0 is the gate of PIT channel 2, bit 1 the speaker, bit 5 the channel 2 output.
const SYSTEM_CONTROL: u16 = 0x61;
/// Channel 2, low byte then high byte, mode 0 (output goes high when the count reaches 0).
const PIT_CHANNEL2_ONE_SHOT: u8 = 0b1011_0000;
/// Gives up on the PIT after this many polls.
const MAX_POLLS: u32 = 50_000_000;

static TICKS: AtomicU64 = AtomicU64::new(0);

pub fn init() {
    let count = interrupts::without_interrupts(measure_tick_count);
    let initial_count = match count {
        Some(count) => {
            trace_info!(
                "[TIMER] APIC timer: {} counts per {} ms, bus about {} MHz",
                count,
                TICK_MS,
                count as u64 * 16 / (TICK_MS as u64 * 1000)
            );
            count
        }
        None => {
            trace_info!("[TIMER] could not measure the APIC timer, using a fixed count");
            FALLBACK_INITIAL_COUNT
        }
    };
    local_apic::configure_timer(APIC_TIMER_VECTOR, initial_count, TIMER_DIVISOR, true);
}

/// How many APIC timer counts (with the divider of 16) pass in one tick, measured with PIT
/// channel 2. That channel can be started and read through port 0x61 without an interrupt.
fn measure_tick_count() -> Option<u32> {
    let pit_count = PIT_HZ * TICK_MS / 1000;
    let mut control: Port<u8> = Port::new(SYSTEM_CONTROL);
    let mut command: Port<u8> = Port::new(PIT_COMMAND);
    let mut channel2: Port<u8> = Port::new(PIT_CHANNEL2);

    unsafe {
        // Gate low (the count does not run yet) and the speaker off.
        let saved = control.read();
        control.write(saved & !0b11);

        command.write(PIT_CHANNEL2_ONE_SHOT);
        channel2.write(pit_count as u8);
        channel2.write((pit_count >> 8) as u8);

        local_apic::start_masked_countdown(u32::MAX, TIMER_DIVISOR);
        // Gate high: the PIT starts counting now.
        control.write((saved & !0b10) | 0b01);

        let mut polls = 0;
        while control.read() & 0x20 == 0 {
            polls += 1;
            if polls == MAX_POLLS {
                break;
            }
        }
        let elapsed = u32::MAX - local_apic::timer_current();
        local_apic::stop_timer();
        control.write(saved);

        if polls == MAX_POLLS || elapsed == 0 {
            None
        } else {
            Some(elapsed)
        }
    }
}

pub fn handle_interrupt() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    crate::kernel_core::scheduler::tick();
    local_apic::eoi();
    crate::kernel_core::scheduler::preempt();
}

pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

/// Time since the timer started (boot), in steps of one tick.
pub fn monotonic_time() -> Duration {
    let nanos = ticks().saturating_mul(TICK_PERIOD_NS);
    Duration::from_nanos(nanos)
}
