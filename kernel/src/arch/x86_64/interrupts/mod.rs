// Interrupt vector definitions for x86_64

pub const APIC_TIMER_VECTOR: u8 = 32; // the first vector after the CPU exceptions
pub const KEYBOARD_VECTOR: u8 = APIC_TIMER_VECTOR + 1;
pub const MOUSE_VECTOR: u8 = APIC_TIMER_VECTOR + 12; // IRQ12
pub const SERIAL_VECTOR: u8 = KEYBOARD_VECTOR + 1;
pub const SYSCALL_VECTOR: u8 = 0x80;
pub const SPURIOUS_VECTOR: u8 = 0xFF;
pub const APIC_ERROR_VECTOR: u8 = 0xFE;

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum InterruptIndex {
    ApicTimer = APIC_TIMER_VECTOR,
    Keyboard = KEYBOARD_VECTOR,
    Serial = SERIAL_VECTOR,
    Mouse = MOUSE_VECTOR,
    Spurious = SPURIOUS_VECTOR,
}

impl InterruptIndex {
    pub fn as_usize(self) -> usize {
        self as usize
    }
}

// PIC module (Programmable Interrupt Controller)
pub mod pic;
