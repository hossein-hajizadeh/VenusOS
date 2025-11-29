use core::{mem, slice, str};

const MULTIBOOT2_MAGIC: u32 = 0x36d7_6289;
const TAG_END: u32 = 0;
const TAG_CMDLINE: u32 = 1;
const TAG_MEMORY_MAP: u32 = 6;

#[repr(C, packed)]
struct TagHeader {
    typ: u32,
    size: u32,
}

#[repr(C, packed)]
struct MemoryMapTag {
    header: TagHeader,
    entry_size: u32,
    entry_version: u32,
    // entries follow
}

#[repr(C, packed)]
struct MemoryMapEntry {
    addr: u64,
    len: u64,
    typ: u32,
    reserved: u32,
}

pub struct BootSummary {
    pub magic_valid: bool,
    pub command_line: Option<&'static str>,
    pub usable_memory_bytes: u64,
}

impl BootSummary {
    const fn invalid() -> Self {
        BootSummary {
            magic_valid: false,
            command_line: None,
            usable_memory_bytes: 0,
        }
    }
}

pub fn parse(magic: u32, info_addr: u64) -> BootSummary {
    if magic != MULTIBOOT2_MAGIC || info_addr == 0 {
        return BootSummary::invalid();
    }

    let base_ptr = info_addr as usize as *const u8;
    if base_ptr.is_null() {
        return BootSummary::invalid();
    }

    unsafe { parse_info(base_ptr) }
}

unsafe fn parse_info(base_ptr: *const u8) -> BootSummary {
    let total_size = *(base_ptr as *const u32) as usize;
    let mut offset = 8; // skip size + reserved

    let mut summary = BootSummary {
        magic_valid: true,
        command_line: None,
        usable_memory_bytes: 0,
    };

    while offset < total_size {
        let tag_ptr = base_ptr.add(offset);
        let header = &*(tag_ptr as *const TagHeader);
        if header.typ == TAG_END {
            break;
        }

        match header.typ {
            TAG_CMDLINE => {
                summary.command_line = parse_cmdline(tag_ptr, header.size as usize);
            }
            TAG_MEMORY_MAP => {
                summary.usable_memory_bytes = summary
                    .usable_memory_bytes
                    .saturating_add(parse_memory_map(tag_ptr, header.size as usize));
            }
            _ => {}
        }

        if header.size == 0 {
            break;
        }

        offset += align_up(header.size as usize, 8);
    }

    summary
}

fn parse_cmdline(tag_ptr: *const u8, size: usize) -> Option<&'static str> {
    if size <= mem::size_of::<TagHeader>() {
        return None;
    }

    let str_ptr = unsafe { tag_ptr.add(mem::size_of::<TagHeader>()) };
    let bytes_len = size - mem::size_of::<TagHeader>();
    let bytes: &'static [u8] = unsafe { slice::from_raw_parts(str_ptr, bytes_len) };
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes_len);
    str::from_utf8(&bytes[..end]).ok()
}

fn parse_memory_map(tag_ptr: *const u8, size: usize) -> u64 {
    if size < mem::size_of::<MemoryMapTag>() {
        return 0;
    }

    let tag = unsafe { &*(tag_ptr as *const MemoryMapTag) };
    let mut total = 0u64;
    let entries_bytes = size - mem::size_of::<MemoryMapTag>();
    let entry_size = tag.entry_size as usize;
    if entry_size == 0 {
        return 0;
    }

    let entries_ptr = unsafe { (tag_ptr as *const u8).add(mem::size_of::<MemoryMapTag>()) };
    let entry_count = entries_bytes / entry_size;

    for i in 0..entry_count {
        let entry_ptr = unsafe { entries_ptr.add(i * entry_size) } as *const MemoryMapEntry;
        let entry = unsafe { &*entry_ptr };
        if entry.typ == 1 {
            total = total.saturating_add(entry.len);
        }
    }

    total
}

const fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}
