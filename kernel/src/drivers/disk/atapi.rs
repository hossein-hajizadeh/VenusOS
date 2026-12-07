//! ATAPI (CD/DVD) driver: legacy IDE ports, PIO, polling.
//!
//! An ATAPI drive sits on the same IDE controller as an ATA disk, but it does not understand
//! READ SECTORS. Instead the host sends the PACKET command (0xA0) followed by a 12-byte SCSI
//! command block, here READ(10), and then reads the 2048-byte sector from the data port.

use core::{
    hint::spin_loop,
    sync::atomic::{AtomicU8, Ordering},
};

use x86_64::instructions::port::Port;

use super::DiskError;
use crate::{trace_info, trace_warn};

pub const CD_SECTOR_SIZE: usize = 2048;

const CMD_IDENTIFY: u8 = 0xEC;
const CMD_IDENTIFY_PACKET: u8 = 0xA1;
const CMD_PACKET: u8 = 0xA0;
const SCSI_READ_10: u8 = 0x28;

const STATUS_ERR: u8 = 0x01;
const STATUS_DRQ: u8 = 0x08;
const STATUS_BSY: u8 = 0x80;

/// Device control: nIEN, we poll instead of taking IRQ 14/15.
const CTRL_NO_INTERRUPTS: u8 = 0x02;

#[derive(Clone, Copy)]
struct Channel {
    io: u16,
    ctrl: u16,
}

const CHANNELS: [Channel; 2] = [
    Channel {
        io: 0x1F0,
        ctrl: 0x3F6,
    },
    Channel {
        io: 0x170,
        ctrl: 0x376,
    },
];

/// Encoded as channel * 2 + drive (0 = master, 1 = slave); 0xFF = no drive.
static DRIVE: AtomicU8 = AtomicU8::new(0xFF);

/// Look for an ATAPI drive on the two legacy IDE channels.
pub fn init() {
    // QEMU and VMware put the CD on the secondary channel by default. The primary master
    // belongs to the ATA disk driver.
    for (channel, drive) in [(1usize, 0u8), (1, 1), (0, 1)] {
        if unsafe { probe(CHANNELS[channel], drive) } {
            DRIVE.store(channel as u8 * 2 + drive, Ordering::Release);
            trace_info!(
                "[CDROM] ATAPI drive on {} {}",
                if channel == 0 { "primary" } else { "secondary" },
                if drive == 0 { "master" } else { "slave" }
            );
            return;
        }
    }
    trace_warn!("[CDROM] no ATAPI drive found");
}

pub fn is_ready() -> bool {
    DRIVE.load(Ordering::Acquire) != 0xFF
}

/// Read one 2048-byte sector. Retries a few times because the first command after the
/// media changes is answered with an error ("unit attention").
pub fn read_sector(lba: u32, buffer: &mut [u8]) -> Result<(), DiskError> {
    let code = DRIVE.load(Ordering::Acquire);
    if code == 0xFF {
        return Err(DiskError::NotInitialized);
    }
    if buffer.len() < CD_SECTOR_SIZE {
        return Err(DiskError::BufferTooSmall);
    }
    let channel = CHANNELS[(code / 2) as usize];
    let drive = code % 2;

    let mut result = Err(DiskError::DeviceFault);
    for _ in 0..3 {
        result = unsafe { read_once(channel, drive, lba, buffer) };
        if result.is_ok() {
            break;
        }
    }
    result
}

unsafe fn read_once(ch: Channel, drive: u8, lba: u32, buffer: &mut [u8]) -> Result<(), DiskError> {
    wait_not_busy(ch)?;
    Port::<u8>::new(ch.io + 6).write(0xA0 | (drive << 4));
    io_delay(ch);
    Port::<u8>::new(ch.io + 1).write(0); // features: PIO, no DMA
    Port::<u8>::new(ch.io + 4).write((CD_SECTOR_SIZE & 0xFF) as u8); // max bytes per DRQ
    Port::<u8>::new(ch.io + 5).write((CD_SECTOR_SIZE >> 8) as u8);
    Port::<u8>::new(ch.io + 7).write(CMD_PACKET);
    wait_data_ready(ch)?;

    let packet: [u8; 12] = [
        SCSI_READ_10,
        0,
        (lba >> 24) as u8,
        (lba >> 16) as u8,
        (lba >> 8) as u8,
        lba as u8,
        0,
        0, // transfer length, high byte
        1, // transfer length, low byte: one sector
        0,
        0,
        0,
    ];
    let mut data = Port::<u16>::new(ch.io);
    for pair in packet.chunks(2) {
        data.write(u16::from_le_bytes([pair[0], pair[1]]));
    }

    wait_data_ready(ch)?;
    let low = Port::<u8>::new(ch.io + 4).read() as usize;
    let high = Port::<u8>::new(ch.io + 5).read() as usize;
    let count = ((high << 8) | low).min(CD_SECTOR_SIZE);
    for chunk in buffer[..count].chunks_mut(2) {
        let word = data.read().to_le_bytes();
        chunk.copy_from_slice(&word[..chunk.len()]);
    }
    wait_not_busy(ch)?;
    if count < CD_SECTOR_SIZE {
        return Err(DiskError::DeviceFault);
    }
    Ok(())
}

/// An ATAPI device aborts IDENTIFY and leaves the signature 0x14/0xEB in the LBA registers.
unsafe fn probe(ch: Channel, drive: u8) -> bool {
    Port::<u8>::new(ch.ctrl).write(CTRL_NO_INTERRUPTS);
    Port::<u8>::new(ch.io + 6).write(0xA0 | (drive << 4));
    io_delay(ch);
    // Nothing on this channel: the floating bus reads as 0xFF.
    if Port::<u8>::new(ch.io + 7).read() == 0xFF {
        return false;
    }
    Port::<u8>::new(ch.io + 2).write(0);
    Port::<u8>::new(ch.io + 3).write(0);
    Port::<u8>::new(ch.io + 4).write(0);
    Port::<u8>::new(ch.io + 5).write(0);
    Port::<u8>::new(ch.io + 7).write(CMD_IDENTIFY);
    io_delay(ch);
    if Port::<u8>::new(ch.io + 7).read() == 0 {
        return false;
    }
    if wait_for(ch, |s| s & STATUS_BSY == 0).is_err() {
        return false;
    }
    let mid = Port::<u8>::new(ch.io + 4).read();
    let high = Port::<u8>::new(ch.io + 5).read();
    if (mid, high) != (0x14, 0xEB) {
        // An ATA disk answered: drain its IDENTIFY data so the channel is idle again.
        if Port::<u8>::new(ch.io + 7).read() & STATUS_DRQ != 0 {
            let mut data = Port::<u16>::new(ch.io);
            for _ in 0..256 {
                let _ = data.read();
            }
        }
        return false;
    }

    Port::<u8>::new(ch.io + 7).write(CMD_IDENTIFY_PACKET);
    if wait_data_ready(ch).is_err() {
        return false;
    }
    let mut data = Port::<u16>::new(ch.io);
    for _ in 0..256 {
        let _ = data.read();
    }
    true
}

unsafe fn wait_not_busy(ch: Channel) -> Result<u8, DiskError> {
    wait_for(ch, |s| s & STATUS_BSY == 0)
}

unsafe fn wait_data_ready(ch: Channel) -> Result<u8, DiskError> {
    let status = wait_for(ch, |s| {
        s & STATUS_BSY == 0 && s & (STATUS_DRQ | STATUS_ERR) != 0
    })?;
    if status & STATUS_ERR != 0 {
        return Err(DiskError::DeviceFault);
    }
    Ok(status)
}

unsafe fn wait_for(ch: Channel, cond: impl Fn(u8) -> bool) -> Result<u8, DiskError> {
    for _ in 0..2_000_000 {
        let status = Port::<u8>::new(ch.ctrl).read();
        if cond(status) {
            return Ok(status);
        }
        spin_loop();
    }
    Err(DiskError::Timeout)
}

unsafe fn io_delay(ch: Channel) {
    let mut port = Port::<u8>::new(ch.ctrl);
    for _ in 0..4 {
        let _ = port.read();
    }
}
