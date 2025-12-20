mod packet;
mod state;

use packet::MousePacket;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const CMD_PORT: u16 = 0x64;

const ENABLE_AUX: u8 = 0xA8;
const WRITE_MOUSE: u8 = 0xD4;
const ENABLE_STREAMING: u8 = 0xF4;

pub fn init() {
    packet::reset();
    unsafe {
        wait_input();
        outb(CMD_PORT, ENABLE_AUX);

        wait_input();
        outb(CMD_PORT, WRITE_MOUSE);
        wait_input();
        outb(DATA_PORT, ENABLE_STREAMING);

        // ACK (0xFA)
        let _ = inb(DATA_PORT);
    }
}

pub fn handle_interrupt() {
    unsafe {
        // Bit 5 = mouse data
        if inb(STATUS_PORT) & 0x20 == 0 {
            return;
        }

        let byte = inb(DATA_PORT);
        if let Some(pkt) = packet::push(byte) {
            handle_packet(pkt);
        }
    }
}

fn handle_packet(pkt: MousePacket) {
    state::update(pkt.dx, pkt.dy);
}

/* ---------- low-level ---------- */

unsafe fn wait_input() {
    while inb(STATUS_PORT) & 0x02 != 0 {}
}

unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    core::arch::asm!("in al, dx", out("al") v, in("dx") port);
    v
}

unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val);
}
