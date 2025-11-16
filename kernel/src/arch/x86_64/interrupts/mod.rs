// Interrupt vector definitions for x86_64

pub const APIC_TIMER_VECTOR: u8 = 32; // اولین وقفه قابل استفاده بعد از استثناها

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum InterruptIndex {
    ApicTimer = APIC_TIMER_VECTOR,
}

impl InterruptIndex {
    pub fn as_usize(self) -> usize {
        self as usize
    }
}
