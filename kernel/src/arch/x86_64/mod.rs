pub mod apic;
pub mod gdt;
pub mod idt;
pub mod interrupts;

pub fn init() {
    gdt::init(); // GDT + TSS
    idt::init(); // IDT
    apic::local_apic::init();
}
