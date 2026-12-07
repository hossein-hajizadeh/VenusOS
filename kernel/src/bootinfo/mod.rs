use core::{mem, slice, str};

const MULTIBOOT2_MAGIC: u32 = 0x36d7_6289;
const TAG_END: u32 = 0;
const TAG_CMDLINE: u32 = 1;
const TAG_MODULE: u32 = 3;
const TAG_FRAMEBUFFER: u32 = 8;
const TAG_MEMORY_MAP: u32 = 6;
const MAX_MEMORY_REGIONS: usize = 32;
const MAX_MODULES: usize = 8;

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

#[repr(C, packed)]
struct ModuleTag {
    header: TagHeader,
    mod_start: u32,
    mod_end: u32,
    // zero-terminated command line follows
}

#[repr(C, packed)]
struct FramebufferTag {
    header: TagHeader,
    addr: u64,
    pitch: u32,
    width: u32,
    height: u32,
    bpp: u8,
    typ: u8,
    _reserved: u16,
}

#[derive(Clone, Copy)]
pub struct MemoryRegion {
    pub start: u64,
    pub len: u64,
}

impl MemoryRegion {
    const fn empty() -> Self {
        MemoryRegion { start: 0, len: 0 }
    }
}

/// A file GRUB loaded next to the kernel (`module2 <path> <cmdline>` in grub.cfg).
#[derive(Clone, Copy)]
pub struct BootModule {
    pub start: u64,
    pub end: u64,
    pub cmdline: &'static str,
}

impl BootModule {
    const fn empty() -> Self {
        BootModule {
            start: 0,
            end: 0,
            cmdline: "",
        }
    }
}

#[derive(Clone, Copy)]
pub struct FramebufferInfo {
    pub addr: u64,
    pub pitch: u32,
    pub width: u32,
    pub height: u32,
    pub bpp: u8,
    pub typ: u8,
}

pub struct BootSummary {
    pub magic_valid: bool,
    pub command_line: Option<&'static str>,
    pub usable_memory_bytes: u64,
    pub framebuffer: Option<FramebufferInfo>,
    memory_regions: [MemoryRegion; MAX_MEMORY_REGIONS],
    memory_region_count: usize,
    modules: [BootModule; MAX_MODULES],
    module_count: usize,
}

impl BootSummary {
    const fn invalid() -> Self {
        BootSummary {
            magic_valid: false,
            command_line: None,
            usable_memory_bytes: 0,
            framebuffer: None,
            memory_regions: [MemoryRegion::empty(); MAX_MEMORY_REGIONS],
            memory_region_count: 0,
            modules: [BootModule::empty(); MAX_MODULES],
            module_count: 0,
        }
    }

    pub fn usable_regions(&self) -> &[MemoryRegion] {
        &self.memory_regions[..self.memory_region_count]
    }

    pub fn modules(&self) -> &[BootModule] {
        &self.modules[..self.module_count]
    }

    fn push_region(&mut self, start: u64, len: u64) {
        if self.memory_region_count < MAX_MEMORY_REGIONS {
            self.memory_regions[self.memory_region_count] = MemoryRegion { start, len };
            self.memory_region_count += 1;
        }
        self.usable_memory_bytes = self.usable_memory_bytes.saturating_add(len);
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
        framebuffer: None,
        memory_regions: [MemoryRegion::empty(); MAX_MEMORY_REGIONS],
        memory_region_count: 0,
        modules: [BootModule::empty(); MAX_MODULES],
        module_count: 0,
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
            TAG_MODULE => parse_module(tag_ptr, header.size as usize, &mut summary),
            TAG_FRAMEBUFFER => parse_framebuffer(tag_ptr, header.size as usize, &mut summary),
            TAG_MEMORY_MAP => parse_memory_map(tag_ptr, header.size as usize, &mut summary),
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

fn parse_module(tag_ptr: *const u8, size: usize, summary: &mut BootSummary) {
    if size < mem::size_of::<ModuleTag>() || summary.module_count >= MAX_MODULES {
        return;
    }

    let tag = unsafe { &*(tag_ptr as *const ModuleTag) };
    let str_ptr = unsafe { tag_ptr.add(mem::size_of::<ModuleTag>()) };
    let str_len = size - mem::size_of::<ModuleTag>();
    let bytes: &'static [u8] = unsafe { slice::from_raw_parts(str_ptr, str_len) };
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(str_len);

    summary.modules[summary.module_count] = BootModule {
        start: tag.mod_start as u64,
        end: tag.mod_end as u64,
        cmdline: str::from_utf8(&bytes[..end]).unwrap_or(""),
    };
    summary.module_count += 1;
}

fn parse_memory_map(tag_ptr: *const u8, size: usize, summary: &mut BootSummary) {
    if size < mem::size_of::<MemoryMapTag>() {
        return;
    }

    let tag = unsafe { &*(tag_ptr as *const MemoryMapTag) };
    let entries_bytes = size - mem::size_of::<MemoryMapTag>();
    let entry_size = tag.entry_size as usize;
    if entry_size == 0 {
        return;
    }

    let entries_ptr = unsafe { (tag_ptr as *const u8).add(mem::size_of::<MemoryMapTag>()) };
    let entry_count = entries_bytes / entry_size;

    for i in 0..entry_count {
        let entry_ptr = unsafe { entries_ptr.add(i * entry_size) } as *const MemoryMapEntry;
        let entry = unsafe { &*entry_ptr };
        if entry.typ == 1 {
            summary.push_region(entry.addr, entry.len);
        }
    }
}

fn parse_framebuffer(tag_ptr: *const u8, size: usize, summary: &mut BootSummary) {
    if size < mem::size_of::<FramebufferTag>() {
        return;
    }

    let tag = unsafe { &*(tag_ptr as *const FramebufferTag) };
    summary.framebuffer = Some(FramebufferInfo {
        addr: tag.addr,
        pitch: tag.pitch,
        width: tag.width,
        height: tag.height,
        bpp: tag.bpp,
        typ: tag.typ,
    });
}

const fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}
