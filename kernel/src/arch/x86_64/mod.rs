use x86_64::instructions::{hlt, port::Port};

pub mod apic;
pub mod fpu;
pub mod gdt;
pub mod idt;
pub mod interrupts;
pub mod syscall_entry;
pub mod user_mode;

pub fn init() {
    gdt::init(); // GDT + TSS
    idt::init(); // IDT
    fpu::init(); // SSE and x87 registers for user programs
    syscall_entry::init(); // the `syscall` instruction
    interrupts::pic::init();
    apic::local_apic::init();
    apic::ioapic::init();
    interrupts::pic::disable();
}

pub fn shutdown() -> ! {
    unsafe {
        vmware_poweroff();
        Port::<u16>::new(0x604).write(0x2000);
        Port::<u16>::new(0xB004).write(0x2000);
        Port::<u8>::new(0xF4).write(0x00);
    }

    loop {
        hlt();
    }
}

pub fn reboot() -> ! {
    unsafe {
        // Fast reset via reset control register.
        Port::<u8>::new(0xCF9).write(0x02);
        Port::<u8>::new(0xCF9).write(0x06);

        // Fallback: keyboard controller.
        let mut port64 = Port::<u8>::new(0x64);
        for _ in 0..10000 {
            let status = port64.read();
            if status & 0x02 == 0 {
                break;
            }
        }
        Port::<u8>::new(0x64).write(0xFE);
    }

    loop {
        hlt();
    }
}

unsafe fn vmware_poweroff() {
    core::arch::asm!(
        "mov eax, 0x564D5868",
        "xor ebx, ebx",
        "mov ecx, 0x0a",
        "mov dx, 0x5658",
        "in eax, dx",
        options(nomem, nostack)
    );
}
