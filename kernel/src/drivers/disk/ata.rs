use core::{
    hint::spin_loop,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use crate::{trace_info, trace_warn};
use x86_64::instructions::port::Port;

const ATA_PRIMARY_IO: u16 = 0x1F0;
const ATA_PRIMARY_CTRL: u16 = 0x3F6;

const REG_DATA: u16 = ATA_PRIMARY_IO + 0;
const REG_SECTOR_COUNT: u16 = ATA_PRIMARY_IO + 2;
const REG_LBA_LOW: u16 = ATA_PRIMARY_IO + 3;
const REG_LBA_MID: u16 = ATA_PRIMARY_IO + 4;
const REG_LBA_HIGH: u16 = ATA_PRIMARY_IO + 5;
const REG_DRIVE_HEAD: u16 = ATA_PRIMARY_IO + 6;
const REG_COMMAND_STATUS: u16 = ATA_PRIMARY_IO + 7;
const REG_ALT_STATUS: u16 = ATA_PRIMARY_CTRL;

const CMD_IDENTIFY: u8 = 0xEC;
const CMD_READ_SECTORS: u8 = 0x20;
const CMD_WRITE_SECTORS: u8 = 0x30;

const STATUS_ERR: u8 = 0x01;
const STATUS_DRQ: u8 = 0x08;
const STATUS_DF: u8 = 0x20;
const STATUS_BSY: u8 = 0x80;

pub const SECTOR_SIZE: usize = 512;

static DEVICE_READY: AtomicBool = AtomicBool::new(false);
static TOTAL_SECTORS: AtomicU32 = AtomicU32::new(0);

#[derive(Debug)]
pub enum DiskError {
    NoDevice,
    NotInitialized,
    #[allow(dead_code)] // error variant kept for completeness
    Busy,
    Timeout,
    DeviceFault,
    BufferTooSmall,
}

pub fn init() {
    match identify_primary() {
        Ok(info) => {
            TOTAL_SECTORS.store(info.total_sectors, Ordering::Relaxed);
            DEVICE_READY.store(true, Ordering::Release);
            trace_info!(
                "[DISK] detected ATA device: {} sectors (~{} MiB)",
                info.total_sectors,
                (info.total_sectors / 2048)
            );
        }
        Err(err) => {
            trace_warn!("[DISK] no ATA device ready: {:?}", err);
        }
    }
}

/// Size of the disk in 512-byte sectors, from IDENTIFY (0 if there is no disk).
pub fn total_sectors() -> u32 {
    TOTAL_SECTORS.load(Ordering::Relaxed)
}

pub fn is_ready() -> bool {
    DEVICE_READY.load(Ordering::Acquire)
}

pub fn self_test() {
    if !DEVICE_READY.load(Ordering::Acquire) {
        trace_warn!("[DISK] self-test skipped: device not ready");
        return;
    }

    let mut buffer = [0u8; SECTOR_SIZE];
    match read_sector(0, &mut buffer) {
        Ok(()) => {
            trace_info!(
                "[DISK] self-test LBA0 OK: signature {:02X?}",
                &buffer[510..512]
            );
        }
        Err(err) => {
            trace_warn!("[DISK] self-test failed: {:?}", err);
        }
    }
}

pub fn read_sector(lba: u32, buffer: &mut [u8]) -> Result<(), DiskError> {
    if !DEVICE_READY.load(Ordering::Acquire) {
        return Err(DiskError::NotInitialized);
    }
    if buffer.len() < SECTOR_SIZE {
        return Err(DiskError::BufferTooSmall);
    }

    unsafe {
        wait_not_busy()?;
        Port::<u8>::new(REG_DRIVE_HEAD).write(0xE0 | ((lba >> 24) as u8 & 0x0F));
        io_delay();
        Port::<u8>::new(REG_SECTOR_COUNT).write(1);
        Port::<u8>::new(REG_LBA_LOW).write(lba as u8);
        Port::<u8>::new(REG_LBA_MID).write((lba >> 8) as u8);
        Port::<u8>::new(REG_LBA_HIGH).write((lba >> 16) as u8);
        Port::<u8>::new(REG_COMMAND_STATUS).write(CMD_READ_SECTORS);
        wait_data_ready()?;

        let mut data_port = Port::<u16>::new(REG_DATA);
        for chunk in buffer[..SECTOR_SIZE].chunks_mut(2) {
            let word = data_port.read();
            chunk[0] = (word & 0xFF) as u8;
            if chunk.len() > 1 {
                chunk[1] = (word >> 8) as u8;
            }
        }
    }

    Ok(())
}

pub fn write_sector(lba: u32, buffer: &[u8]) -> Result<(), DiskError> {
    if !DEVICE_READY.load(Ordering::Acquire) {
        return Err(DiskError::NotInitialized);
    }
    if buffer.len() < SECTOR_SIZE {
        return Err(DiskError::BufferTooSmall);
    }

    unsafe {
        wait_not_busy()?;
        Port::<u8>::new(REG_DRIVE_HEAD).write(0xE0 | ((lba >> 24) as u8 & 0x0F));
        io_delay();
        Port::<u8>::new(REG_SECTOR_COUNT).write(1);
        Port::<u8>::new(REG_LBA_LOW).write(lba as u8);
        Port::<u8>::new(REG_LBA_MID).write((lba >> 8) as u8);
        Port::<u8>::new(REG_LBA_HIGH).write((lba >> 16) as u8);
        Port::<u8>::new(REG_COMMAND_STATUS).write(CMD_WRITE_SECTORS);
        wait_data_ready()?;

        let mut data_port = Port::<u16>::new(REG_DATA);
        for chunk in buffer[..SECTOR_SIZE].chunks(2) {
            let lo = chunk[0] as u16;
            let hi = if chunk.len() > 1 { chunk[1] as u16 } else { 0 };
            data_port.write((hi << 8) | lo);
        }
        wait_not_busy()?;
    }

    Ok(())
}

struct IdentifyInfo {
    total_sectors: u32,
}

fn identify_primary() -> Result<IdentifyInfo, DiskError> {
    unsafe {
        Port::<u8>::new(REG_DRIVE_HEAD).write(0xE0);
        io_delay();
        Port::<u8>::new(REG_SECTOR_COUNT).write(0);
        Port::<u8>::new(REG_LBA_LOW).write(0);
        Port::<u8>::new(REG_LBA_MID).write(0);
        Port::<u8>::new(REG_LBA_HIGH).write(0);
        Port::<u8>::new(REG_COMMAND_STATUS).write(CMD_IDENTIFY);

        let status = Port::<u8>::new(REG_COMMAND_STATUS).read();
        if status == 0 {
            return Err(DiskError::NoDevice);
        }

        let status = wait_data_ready()?;
        if status & STATUS_ERR != 0 {
            return Err(DiskError::DeviceFault);
        }

        let mut data_port = Port::<u16>::new(REG_DATA);
        let mut identify = [0u16; 256];
        for word in identify.iter_mut() {
            *word = data_port.read();
        }

        let total_sectors = ((identify[61] as u32) << 16) | identify[60] as u32;

        Ok(IdentifyInfo { total_sectors })
    }
}

unsafe fn wait_not_busy() -> Result<u8, DiskError> {
    wait_for(|status| status & STATUS_BSY == 0)?;
    let status = Port::<u8>::new(REG_ALT_STATUS).read();
    if status & STATUS_DF != 0 {
        Err(DiskError::DeviceFault)
    } else {
        Ok(status)
    }
}

unsafe fn wait_data_ready() -> Result<u8, DiskError> {
    wait_for(|status| status & STATUS_BSY == 0 && status & STATUS_DRQ != 0)
}

unsafe fn wait_for<F>(cond: F) -> Result<u8, DiskError>
where
    F: Fn(u8) -> bool,
{
    const MAX_SPINS: usize = 1_000_000;
    for _ in 0..MAX_SPINS {
        let status = Port::<u8>::new(REG_ALT_STATUS).read();
        if cond(status) {
            if status & STATUS_ERR != 0 {
                return Err(DiskError::DeviceFault);
            }
            return Ok(status);
        }
        spin_loop();
    }
    Err(DiskError::Timeout)
}

unsafe fn io_delay() {
    let mut port = Port::<u8>::new(REG_ALT_STATUS);
    let _ = port.read();
    let _ = port.read();
    let _ = port.read();
    let _ = port.read();
}
