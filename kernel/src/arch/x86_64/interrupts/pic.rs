use core::arch::asm;

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

const ICW1_INIT: u8 = 0x10;
const ICW1_ICW4: u8 = 0x01;
const ICW4_8086: u8 = 0x01;
#[allow(dead_code)] // not called yet
const PIC_EOI: u8 = 0x20;

pub fn init() {
    unsafe {
        let mask1 = inb(PIC1_DATA);
        let mask2 = inb(PIC2_DATA);

        outb(PIC1_CMD, ICW1_INIT | ICW1_ICW4);
        outb(PIC2_CMD, ICW1_INIT | ICW1_ICW4);
        outb(PIC1_DATA, 0x20);
        outb(PIC2_DATA, 0x28);
        outb(PIC1_DATA, 4);
        outb(PIC2_DATA, 2);
        outb(PIC1_DATA, ICW4_8086);
        outb(PIC2_DATA, ICW4_8086);

        /*outb(PIC1_DATA, (mask1 & 0xFF) | 0b1111_1101); // enable only IRQ1
        outb(PIC2_DATA, mask2 | 0xFF); */

        // PIC1: enable IRQ1 (keyboard) + IRQ2 (cascade)
        outb(PIC1_DATA, !((1 << 1) | (1 << 2)));
        // PIC2: enable IRQ12 (bit 4)
        outb(PIC2_DATA, !(1 << 4));

        // enable IRQ1 (keyboard) + IRQ12 (mouse)
        outb(PIC1_DATA, mask1 & !(1 << 1)); // IRQ1
        outb(PIC2_DATA, mask2 & !(1 << 4)); // IRQ12
    }
}

pub fn disable() {
    unsafe {
        outb(PIC1_DATA, 0xFF);
        outb(PIC2_DATA, 0xFF);
    }
}

#[allow(dead_code)] // not called yet
pub fn notify_end_of_interrupt(irq: u8) {
    unsafe {
        if irq >= 8 {
            outb(PIC2_CMD, PIC_EOI);
        }
        outb(PIC1_CMD, PIC_EOI);
    }
}

unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack, preserves_flags));
    value
}
