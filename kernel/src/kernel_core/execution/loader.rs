//! ELF loader for user programs.
//!
//! Provides a very small 64-bit little-endian ELF parser that can map
//! loadable segments directly into a user [`AddressSpace`].
//!
//! Two kinds of programs are loaded:
//! - `ET_EXEC`, a fixed-address executable (the Rust programs, linked at 0x8000400000). Its
//!   segments go exactly where the file says.
//! - `ET_DYN`, a position-independent executable (the C programs, built with
//!   `musl-gcc -static-pie`). Its addresses start at 0, so the loader adds [`PIE_LOAD_BASE`].
//!   The program fixes its own pointers at startup (musl's `rcrt1`), the kernel applies no
//!   relocations.

use core::ptr;

use x86_64::{
    structures::paging::{PageTableFlags, Size4KiB},
    VirtAddr,
};

use crate::{
    kernel_core::{
        memory::mem,
        process::{AddressSpace, DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP, USER_VIRT_BASE},
    },
    trace_info,
};

/// Where a position-independent program is placed: the same address the Rust programs are
/// linked at, 4 MiB into user space.
pub const PIE_LOAD_BASE: u64 = USER_VIRT_BASE + 0x40_0000;

/// Segments must stay inside user space and below the user stack.
const USER_LOAD_END: u64 = DEFAULT_USER_STACK_TOP - DEFAULT_USER_STACK_SIZE;

/// Result of loading an ELF image.
pub struct ElfLoadResult {
    /// Virtual entry point of the loaded binary.
    pub entry: VirtAddr,
    /// Where the program headers are in the program's memory, if a segment holds them. A C
    /// program reads them at startup (auxv `AT_PHDR`) to find its own load address.
    pub program_headers: Option<u64>,
    /// Number of program headers (auxv `AT_PHNUM`).
    pub program_header_count: u16,
    /// The first page above the program's segments; its heap (`brk`) starts here.
    pub end: u64,
}

/// Size of one program header (auxv `AT_PHENT`).
pub const PROGRAM_HEADER_ENTRY_SIZE: u64 = PROGRAM_HEADER_SIZE as u64;

/// Possible failures while parsing or mapping an ELF image.
#[derive(Debug)]
pub enum ElfLoadError {
    TooSmall,
    InvalidMagic,
    UnsupportedClass,
    UnsupportedEncoding,
    UnsupportedVersion,
    UnsupportedType,
    UnsupportedMachine,
    MissingProgramHeaders,
    Truncated,
    AddressOverflow,
    InvalidSegment,
    /// A segment would land outside user space (in the kernel half, or on the stack).
    OutsideUserSpace,
    FrameExhausted,
    MapFailed,
}

const ELF_MAGIC: &[u8; 4] = b"\x7FELF";
const ELF_CLASS_64: u8 = 2;
const ELF_DATA_LITTLE: u8 = 1;
const ELF_VERSION_CURRENT: u8 = 1;
const ELF_TYPE_EXEC: u16 = 2;
const ELF_TYPE_DYN: u16 = 3;
const ELF_MACHINE_X86_64: u16 = 0x3E;

const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const PAGE_SIZE: u64 = Size4KiB::SIZE;
use x86_64::structures::paging::PageSize;

/// Load an ELF image into the provided address space.
pub fn load_elf_image(space: &AddressSpace, image: &[u8]) -> Result<ElfLoadResult, ElfLoadError> {
    trace_info!("[ELF] loading image ({} bytes)", image.len());
    let header = ElfHeader::parse(image)?;
    let base = if header.elf_type == ELF_TYPE_DYN {
        PIE_LOAD_BASE
    } else {
        0
    };
    let entry = header
        .entry
        .checked_add(base)
        .ok_or(ElfLoadError::AddressOverflow)?;
    trace_info!(
        "[ELF] {} at base {:#x}, entry {:#x}, {} program headers",
        if base == 0 { "fixed-address" } else { "position-independent" },
        base,
        entry,
        header.program_header_count
    );

    let mut program_headers = None;
    let mut end = 0u64;
    for header_result in header.program_headers(image)? {
        let mut ph = header_result?;
        if ph.kind != PT_LOAD {
            continue;
        }
        ph.virt_addr = ph
            .virt_addr
            .checked_add(base)
            .ok_or(ElfLoadError::AddressOverflow)?;
        map_segment(space, image, &ph)?;
        end = end.max(align_up(ph.virt_addr + ph.mem_size, PAGE_SIZE));
        // The segment that holds the program headers in the file also holds them in memory.
        let phoff = header.program_header_offset;
        if phoff >= ph.offset && phoff < ph.offset + ph.file_size {
            program_headers = Some(ph.virt_addr + (phoff - ph.offset));
        }
    }

    Ok(ElfLoadResult {
        entry: VirtAddr::new(entry),
        program_headers,
        program_header_count: header.program_header_count,
        end,
    })
}

fn map_segment(
    space: &AddressSpace,
    image: &[u8],
    header: &ProgramHeader,
) -> Result<(), ElfLoadError> {
    if header.mem_size == 0 {
        return Ok(());
    }

    if header.file_size > header.mem_size {
        return Err(ElfLoadError::InvalidSegment);
    }

    let file_range_end = header
        .offset
        .checked_add(header.file_size)
        .ok_or(ElfLoadError::AddressOverflow)?;
    let image_len = image.len() as u64;
    if file_range_end > image_len {
        return Err(ElfLoadError::Truncated);
    }

    let start = align_down(header.virt_addr, PAGE_SIZE);
    let end = align_up(
        header
            .virt_addr
            .checked_add(header.mem_size)
            .ok_or(ElfLoadError::AddressOverflow)?,
        PAGE_SIZE,
    );
    if start < USER_VIRT_BASE || end > USER_LOAD_END {
        return Err(ElfLoadError::OutsideUserSpace);
    }
    let file_limit = header
        .virt_addr
        .checked_add(header.file_size)
        .ok_or(ElfLoadError::AddressOverflow)?;

    let flags = segment_flags(header.flags);
    trace_info!(
        "[ELF] map segment {:#x}-{:#x} (file {} bytes, flags {:#x})",
        start,
        end,
        header.file_size,
        header.flags
    );

    let mut page = start;
    while page < end {
        let frame = mem::allocate_frame().ok_or(ElfLoadError::FrameExhausted)?;
        mem::zero_frame(frame);

        mem::map_frame_in_space(space.cr3_frame(), page, frame, flags)
            .map_err(|_| ElfLoadError::MapFailed)?;

        let copy_start = page.max(header.virt_addr);
        let copy_end = (page + PAGE_SIZE).min(file_limit);
        if copy_start < copy_end {
            let src_offset = header
                .offset
                .checked_add(copy_start - header.virt_addr)
                .ok_or(ElfLoadError::AddressOverflow)?;
            let dest_offset = copy_start - page;
            let len = copy_end - copy_start;
            let max_end = src_offset
                .checked_add(len)
                .ok_or(ElfLoadError::AddressOverflow)?;
            if src_offset > image_len || max_end > image_len {
                return Err(ElfLoadError::Truncated);
            }
            unsafe {
                ptr::copy_nonoverlapping(
                    image.as_ptr().add(src_offset as usize),
                    (frame.start_address().as_u64() + dest_offset) as *mut u8,
                    len as usize,
                );
            }
        }

        page = page.saturating_add(PAGE_SIZE);
    }

    Ok(())
}

fn segment_flags(raw: u32) -> PageTableFlags {
    let mut flags = PageTableFlags::USER_ACCESSIBLE;
    if (raw & PF_W) != 0 {
        flags |= PageTableFlags::WRITABLE;
    }
    if (raw & PF_X) == 0 {
        flags |= PageTableFlags::NO_EXECUTE;
    }
    flags
}

struct ElfHeader {
    entry: u64,
    program_header_offset: u64,
    program_header_entry_size: u16,
    program_header_count: u16,
    elf_type: u16,
    #[allow(dead_code)] // kept for debugging
    machine: u16,
}

impl ElfHeader {
    fn parse(image: &[u8]) -> Result<Self, ElfLoadError> {
        if image.len() < ELF_HEADER_SIZE {
            return Err(ElfLoadError::TooSmall);
        }
        if &image[..4] != ELF_MAGIC {
            return Err(ElfLoadError::InvalidMagic);
        }
        if image[4] != ELF_CLASS_64 {
            return Err(ElfLoadError::UnsupportedClass);
        }
        if image[5] != ELF_DATA_LITTLE {
            return Err(ElfLoadError::UnsupportedEncoding);
        }
        if image[6] != ELF_VERSION_CURRENT {
            return Err(ElfLoadError::UnsupportedVersion);
        }

        let elf_type = read_u16(image, 16)?;
        if elf_type != ELF_TYPE_EXEC && elf_type != ELF_TYPE_DYN {
            return Err(ElfLoadError::UnsupportedType);
        }

        let machine = read_u16(image, 18)?;
        if machine != ELF_MACHINE_X86_64 {
            return Err(ElfLoadError::UnsupportedMachine);
        }

        let entry = read_u64(image, 24)?;
        let phoff = read_u64(image, 32)?;
        let phentsize = read_u16(image, 54)?;
        let phnum = read_u16(image, 56)?;

        if phnum == 0 {
            return Err(ElfLoadError::MissingProgramHeaders);
        }

        if phentsize as usize != PROGRAM_HEADER_SIZE {
            return Err(ElfLoadError::UnsupportedVersion);
        }

        Ok(Self {
            entry,
            program_header_offset: phoff,
            program_header_entry_size: phentsize,
            program_header_count: phnum,
            elf_type,
            machine,
        })
    }

    fn program_headers<'a>(&self, image: &'a [u8]) -> Result<ProgramHeaderIter<'a>, ElfLoadError> {
        if self.program_header_offset > usize::MAX as u64 {
            return Err(ElfLoadError::Truncated);
        }
        let total_size = (self.program_header_entry_size as u64)
            .checked_mul(self.program_header_count as u64)
            .ok_or(ElfLoadError::AddressOverflow)?;
        let end = self
            .program_header_offset
            .checked_add(total_size)
            .ok_or(ElfLoadError::AddressOverflow)?;
        if end as u64 > image.len() as u64 {
            return Err(ElfLoadError::Truncated);
        }
        Ok(ProgramHeaderIter {
            image,
            offset: self.program_header_offset as usize,
            remaining: self.program_header_count as usize,
            stride: self.program_header_entry_size as usize,
        })
    }
}

struct ProgramHeaderIter<'a> {
    image: &'a [u8],
    offset: usize,
    remaining: usize,
    stride: usize,
}

impl<'a> Iterator for ProgramHeaderIter<'a> {
    type Item = Result<ProgramHeader, ElfLoadError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        let start = self.offset;
        let end = match start.checked_add(self.stride) {
            Some(val) => val,
            None => {
                self.remaining = 0;
                return Some(Err(ElfLoadError::Truncated));
            }
        };
        if end > self.image.len() {
            self.remaining = 0;
            return Some(Err(ElfLoadError::Truncated));
        }

        self.offset = end;
        self.remaining -= 1;
        Some(ProgramHeader::parse(&self.image[start..end]))
    }
}

struct ProgramHeader {
    kind: u32,
    flags: u32,
    offset: u64,
    virt_addr: u64,
    file_size: u64,
    mem_size: u64,
    #[allow(dead_code)] // kept for debugging
    align: u64,
}

impl ProgramHeader {
    fn parse(bytes: &[u8]) -> Result<Self, ElfLoadError> {
        if bytes.len() < PROGRAM_HEADER_SIZE {
            return Err(ElfLoadError::Truncated);
        }
        Ok(Self {
            kind: read_u32(bytes, 0)?,
            flags: read_u32(bytes, 4)?,
            offset: read_u64(bytes, 8)?,
            virt_addr: read_u64(bytes, 16)?,
            file_size: read_u64(bytes, 32)?,
            mem_size: read_u64(bytes, 40)?,
            align: read_u64(bytes, 48)?,
        })
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ElfLoadError> {
    Ok(u16::from_le_bytes(read_bytes(bytes, offset)?))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ElfLoadError> {
    Ok(u32::from_le_bytes(read_bytes(bytes, offset)?))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, ElfLoadError> {
    Ok(u64::from_le_bytes(read_bytes(bytes, offset)?))
}

fn read_bytes<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], ElfLoadError> {
    let end = offset.checked_add(N).ok_or(ElfLoadError::AddressOverflow)?;
    let slice = bytes.get(offset..end).ok_or(ElfLoadError::Truncated)?;
    let mut out = [0u8; N];
    out.copy_from_slice(slice);
    Ok(out)
}

fn align_down(value: u64, align: u64) -> u64 {
    if align <= 1 {
        return value;
    }
    value - (value % align)
}

fn align_up(value: u64, align: u64) -> u64 {
    if align <= 1 {
        return value;
    }
    ((value + align - 1) / align) * align
}
