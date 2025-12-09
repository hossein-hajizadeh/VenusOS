pub mod apic;
pub mod gdt;
pub mod idt;
pub mod interrupts;
pub mod pic;

pub fn init() {
    gdt::init(); // GDT + TSS
    idt::init(); // IDT
    pic::init();
    apic::local_apic::init();
    apic::ioapic::init();
    pic::disable();
}
