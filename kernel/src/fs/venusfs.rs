use alloc::vec::Vec;
use core::{
    convert::TryInto,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    fs::block_device::{self, BlockDevice, BlockError},
    trace_info, trace_warn,
};
use spin::RwLock;

const SUPERBLOCK_LBA: u32 = 1;
const DIR_START_LBA: u32 = 2;
const DIR_SECTORS: usize = 4;
const BLOCK_SIZE: usize = 512;
const DIR_BUFFER_LEN: usize = DIR_SECTORS * BLOCK_SIZE;
const NAME_LEN: usize = 16;
const ENTRY_SIZE: usize = 32;
const DIRECTORY_ENTRIES: usize = (DIR_BUFFER_LEN / ENTRY_SIZE);
const SIGNATURE: &[u8; 8] = b"VENUSFS\0";
const VERSION: u32 = 1;

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static DEVICE: RwLock<Option<&'static dyn BlockDevice>> = RwLock::new(None);

#[derive(Clone, Copy)]
struct Superblock {
    next_free_lba: u32,
}

impl Superblock {
    const fn empty() -> Self {
        Self {
            next_free_lba: DIR_START_LBA as u32 + DIR_SECTORS as u32,
        }
    }
}

#[derive(Clone, Copy)]
struct DirEntry {
    name: [u8; NAME_LEN],
    start_lba: u32,
    sectors: u32,
    length: u32,
    flags: u32,
}

impl DirEntry {
    const fn empty() -> Self {
        Self {
            name: [0; NAME_LEN],
            start_lba: 0,
            sectors: 0,
            length: 0,
            flags: 0,
        }
    }

    fn is_used(&self) -> bool {
        self.flags & 1 != 0 && self.sectors > 0
    }

    fn set_name(&mut self, name: &str) {
        self.name.fill(0);
        let bytes = name.as_bytes();
        let len = bytes.len().min(NAME_LEN);
        self.name[..len].copy_from_slice(&bytes[..len]);
    }

    fn name_str(&self) -> Option<&str> {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
        core::str::from_utf8(&self.name[..end]).ok()
    }
}

static mut SUPERBLOCK: Superblock = Superblock::empty();
static mut DIRECTORY: [DirEntry; DIRECTORY_ENTRIES] = [DirEntry::empty(); DIRECTORY_ENTRIES];

#[derive(Debug)]
pub enum FsError {
    Block(BlockError),
    NameTooLong,
    NotFound,
    DirectoryFull,
    NotInitialized,
    UnsupportedBlockSize,
    NoBlockDevice,
}

impl From<BlockError> for FsError {
    fn from(value: BlockError) -> Self {
        FsError::Block(value)
    }
}

pub fn init() {
    init_with_device(block_device::disk::device());
}

pub fn init_with_device(device: &'static dyn BlockDevice) {
    if let Err(err) = configure_device(device) {
        trace_warn!("[FS] failed to configure device: {:?}", err);
        return;
    }

    let result = mount_or_format();
    match result {
        Ok(()) => {
            trace_info!("[FS] venusfs ready");
        }
        Err(err) => {
            trace_warn!("[FS] failed to init filesystem: {:?}", err);
        }
    }
}

pub fn list_files<F>(mut visit: F) -> Result<(), FsError>
where
    F: FnMut(&str, u32),
{
    ensure_ready()?;
    load_directory()?;
    unsafe {
        for entry in DIRECTORY.iter() {
            if entry.is_used() {
                if let Some(name) = entry.name_str() {
                    visit(name, entry.length);
                }
            }
        }
    }
    Ok(())
}

pub fn read_file(name: &str, out: &mut Vec<u8>) -> Result<(), FsError> {
    ensure_ready()?;
    load_directory()?;
    let entry = find_entry(name)?.clone();
    out.clear();
    out.reserve(entry.length as usize);
    let mut sector = [0u8; BLOCK_SIZE];
    let mut remaining = entry.length as usize;
    for offset in 0..entry.sectors {
        read_block(entry.start_lba + offset, &mut sector)?;
        if remaining == 0 {
            break;
        }
        let take = remaining.min(BLOCK_SIZE);
        out.extend_from_slice(&sector[..take]);
        remaining -= take;
    }
    Ok(())
}

pub fn write_file(name: &str, data: &[u8]) -> Result<(), FsError> {
    ensure_ready()?;
    load_directory()?;
    if name.len() == 0 || name.len() > NAME_LEN {
        return Err(FsError::NameTooLong);
    }

    let sectors_needed = ((data.len() + BLOCK_SIZE - 1) / BLOCK_SIZE).max(1) as u32;

    let mut entry_idx = find_entry_index(name);
    if entry_idx.is_none() {
        entry_idx = find_free_entry();
    }
    let idx = entry_idx.ok_or(FsError::DirectoryFull)?;

    let start_lba = unsafe { SUPERBLOCK.next_free_lba };

    let mut sector = [0u8; BLOCK_SIZE];
    for i in 0..sectors_needed as usize {
        let offset = i * BLOCK_SIZE;
        sector.fill(0);
        if offset < data.len() {
            let chunk = &data[offset..data.len().min(offset + BLOCK_SIZE)];
            sector[..chunk.len()].copy_from_slice(chunk);
        }
        write_block(start_lba + i as u32, &sector)?;
    }

    unsafe {
        let entry = &mut DIRECTORY[idx];
        entry.set_name(name);
        entry.start_lba = start_lba;
        entry.sectors = sectors_needed;
        entry.length = data.len() as u32;
        entry.flags = 1;
        SUPERBLOCK.next_free_lba = start_lba + sectors_needed;
        flush_directory()?;
        flush_superblock()?;
    }

    Ok(())
}

pub fn delete_file(name: &str) -> Result<(), FsError> {
    ensure_ready()?;
    load_directory()?;
    let idx = find_entry_index(name).ok_or(FsError::NotFound)?;
    unsafe {
        DIRECTORY[idx] = DirEntry::empty();
        flush_directory()?;
    }
    Ok(())
}

pub fn format() -> Result<(), FsError> {
    unsafe {
        SUPERBLOCK = Superblock::empty();
    }
    let mut zero = [0u8; BLOCK_SIZE];
    write_block(SUPERBLOCK_LBA, &zero)?;
    for i in 0..DIR_SECTORS {
        write_block(DIR_START_LBA + i as u32, &zero)?;
    }
    unsafe {
        DIRECTORY = [DirEntry::empty(); DIRECTORY_ENTRIES];
        write_superblock_with_signature()?;
        flush_directory()?;
    }
    INITIALIZED.store(true, Ordering::Release);
    Ok(())
}

fn mount_or_format() -> Result<(), FsError> {
    match load_superblock() {
        Ok(()) => {
            load_directory()?;
            INITIALIZED.store(true, Ordering::Release);
            Ok(())
        }
        Err(FsError::NotFound) => format(),
        Err(err) => Err(err),
    }
}

fn ensure_ready() -> Result<(), FsError> {
    if INITIALIZED.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(FsError::NotInitialized)
    }
}

fn load_superblock() -> Result<(), FsError> {
    let mut sector = [0u8; BLOCK_SIZE];
    read_block(SUPERBLOCK_LBA, &mut sector)?;
    if &sector[..SIGNATURE.len()] != SIGNATURE {
        return Err(FsError::NotFound);
    }
    let version = u32::from_le_bytes(sector[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(FsError::NotFound);
    }
    let next_free = u32::from_le_bytes(sector[20..24].try_into().unwrap());
    unsafe {
        SUPERBLOCK.next_free_lba = next_free.max(DIR_START_LBA + DIR_SECTORS as u32);
    }
    Ok(())
}

fn load_directory() -> Result<(), FsError> {
    let mut buffer = [0u8; DIR_BUFFER_LEN];
    for i in 0..DIR_SECTORS {
        let mut sector = [0u8; BLOCK_SIZE];
        read_block(DIR_START_LBA + i as u32, &mut sector)?;
        let start = i * BLOCK_SIZE;
        buffer[start..start + BLOCK_SIZE].copy_from_slice(&sector);
    }

    for (idx, entry) in unsafe { DIRECTORY.iter_mut().enumerate() } {
        let base = idx * ENTRY_SIZE;
        let slice = &buffer[base..base + ENTRY_SIZE];
        entry.name.copy_from_slice(&slice[..NAME_LEN]);
        entry.start_lba = u32::from_le_bytes(slice[NAME_LEN..NAME_LEN + 4].try_into().unwrap());
        entry.sectors = u32::from_le_bytes(slice[NAME_LEN + 4..NAME_LEN + 8].try_into().unwrap());
        entry.length = u32::from_le_bytes(slice[NAME_LEN + 8..NAME_LEN + 12].try_into().unwrap());
        entry.flags = u32::from_le_bytes(slice[NAME_LEN + 12..NAME_LEN + 16].try_into().unwrap());
    }
    Ok(())
}

fn write_superblock_with_signature() -> Result<(), FsError> {
    let mut sector = [0u8; BLOCK_SIZE];
    sector[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
    sector[8..12].copy_from_slice(&VERSION.to_le_bytes());
    sector[12..16].copy_from_slice(&(DIR_START_LBA as u32).to_le_bytes());
    sector[16..20].copy_from_slice(&(DIR_SECTORS as u32).to_le_bytes());
    let next = unsafe { SUPERBLOCK.next_free_lba };
    sector[20..24].copy_from_slice(&next.to_le_bytes());
    write_block(SUPERBLOCK_LBA, &sector)?;
    Ok(())
}

fn flush_superblock() -> Result<(), FsError> {
    write_superblock_with_signature()
}

fn flush_directory() -> Result<(), FsError> {
    let mut buffer = [0u8; DIR_BUFFER_LEN];
    for (idx, entry) in unsafe { DIRECTORY.iter().enumerate() } {
        let base = idx * ENTRY_SIZE;
        buffer[base..base + NAME_LEN].copy_from_slice(&entry.name);
        buffer[base + NAME_LEN..base + NAME_LEN + 4]
            .copy_from_slice(&entry.start_lba.to_le_bytes());
        buffer[base + NAME_LEN + 4..base + NAME_LEN + 8]
            .copy_from_slice(&entry.sectors.to_le_bytes());
        buffer[base + NAME_LEN + 8..base + NAME_LEN + 12]
            .copy_from_slice(&entry.length.to_le_bytes());
        buffer[base + NAME_LEN + 12..base + NAME_LEN + 16]
            .copy_from_slice(&entry.flags.to_le_bytes());
    }

    for i in 0..DIR_SECTORS {
        let start = i * BLOCK_SIZE;
        let sector = &buffer[start..start + BLOCK_SIZE];
        write_block(DIR_START_LBA + i as u32, sector)?;
    }
    Ok(())
}

fn find_entry(name: &str) -> Result<DirEntry, FsError> {
    find_entry_index(name)
        .map(|idx| unsafe { DIRECTORY[idx] })
        .ok_or(FsError::NotFound)
}

fn find_entry_index(name: &str) -> Option<usize> {
    unsafe {
        DIRECTORY.iter().position(|entry| {
            entry.is_used() && entry.name_str().map(|n| n == name).unwrap_or(false)
        })
    }
}

fn find_free_entry() -> Option<usize> {
    unsafe { DIRECTORY.iter().position(|entry| !entry.is_used()) }
}

fn configure_device(device: &'static dyn BlockDevice) -> Result<(), FsError> {
    if device.block_size() != BLOCK_SIZE {
        return Err(FsError::UnsupportedBlockSize);
    }
    *DEVICE.write() = Some(device);
    Ok(())
}

fn block_device() -> Result<&'static dyn BlockDevice, FsError> {
    DEVICE
        .read()
        .as_ref()
        .copied()
        .ok_or(FsError::NoBlockDevice)
}

fn read_block(lba: u32, buffer: &mut [u8]) -> Result<(), FsError> {
    let device = block_device()?;
    device.read_block(lba, buffer).map_err(FsError::from)
}

fn write_block(lba: u32, buffer: &[u8]) -> Result<(), FsError> {
    let device = block_device()?;
    device.write_block(lba, buffer).map_err(FsError::from)
}
