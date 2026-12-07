mod packet;
mod state;

use core::sync::atomic::{AtomicBool, Ordering};

use packet::MousePacket;

/// The mouse is switched off for now: `init` turns the controller's mouse port off instead of
/// starting the mouse. Set this to true to use the mouse again.
pub const MOUSE_ENABLED: bool = false;

/// True once the mouse has been started; bytes that arrive otherwise are dropped.
static ACTIVE: AtomicBool = AtomicBool::new(false);

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const CMD_PORT: u16 = 0x64;

const ENABLE_AUX: u8 = 0xA8;
const DISABLE_AUX: u8 = 0xA7;
const WRITE_MOUSE: u8 = 0xD4;
const ENABLE_STREAMING: u8 = 0xF4;

const READ_CONFIG: u8 = 0x20;
const WRITE_CONFIG: u8 = 0x60;
/// Controller configuration byte: bit 1 enables IRQ 12, bit 5 set means the mouse clock is off.
const CONFIG_MOUSE_IRQ: u8 = 0x02;
const CONFIG_MOUSE_CLOCK_OFF: u8 = 0x20;

pub fn init() {
    packet::reset();
    if !MOUSE_ENABLED {
        disable();
        return;
    }
    unsafe {
        wait_input();
        outb(CMD_PORT, ENABLE_AUX);

        // Not every BIOS turns on the mouse interrupt. Without it, mouse bytes stay in the
        // controller's only output buffer and the keyboard's bytes get stuck behind them.
        wait_input();
        outb(CMD_PORT, READ_CONFIG);
        wait_output();
        let config = (inb(DATA_PORT) | CONFIG_MOUSE_IRQ) & !CONFIG_MOUSE_CLOCK_OFF;
        wait_input();
        outb(CMD_PORT, WRITE_CONFIG);
        wait_input();
        outb(DATA_PORT, config);

        wait_input();
        outb(CMD_PORT, WRITE_MOUSE);
        wait_input();
        outb(DATA_PORT, ENABLE_STREAMING);

        // ACK (0xFA)
        wait_output();
        let _ = inb(DATA_PORT);
    }
    ACTIVE.store(true, Ordering::Release);
}

/// Turn the mouse port off: no mouse interrupt and no mouse clock, so the mouse sends nothing
/// and only the keyboard uses the controller.
fn disable() {
    unsafe {
        wait_input();
        outb(CMD_PORT, DISABLE_AUX);
        wait_input();
        outb(CMD_PORT, READ_CONFIG);
        wait_output();
        let config = (inb(DATA_PORT) & !CONFIG_MOUSE_IRQ) | CONFIG_MOUSE_CLOCK_OFF;
        wait_input();
        outb(CMD_PORT, WRITE_CONFIG);
        wait_input();
        outb(DATA_PORT, config);
    }
    crate::trace_info!("[MOUSE] mouse is turned off");
}

/// One byte from the PS/2 controller that belongs to the mouse (see `drivers::ps2`).
pub fn handle_byte(byte: u8) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    if let Some(pkt) = packet::push(byte) {
        handle_packet(pkt);
    }
}

fn handle_packet(pkt: MousePacket) {
    state::update(pkt.dx, pkt.dy);
}

/* ---------- low-level ---------- */

unsafe fn wait_input() {
    while inb(STATUS_PORT) & 0x02 != 0 {}
}

/// Wait until the controller has a byte for us, with a limit in case none comes.
unsafe fn wait_output() {
    for _ in 0..100_000 {
        if inb(STATUS_PORT) & 0x01 != 0 {
            return;
        }
    }
}

unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    core::arch::asm!("in al, dx", out("al") v, in("dx") port);
    v
}

unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val);
}
