//! Memory for C programs: `brk`, `mmap` and `munmap`, which `malloc` asks for memory with, and
//! `mprotect`, with which glibc makes part of its data read-only once it has set it up.
//!
//! A program's address space, from the bottom of user space:
//!
//! ```text
//! 0x80_0040_0000   the program (code and data, from the ELF file)
//!                  the heap: grows up from the end of the program with brk, at most 1 GiB
//! 0xC0_0000_0000   mmap'ed memory: each call takes the next free addresses
//!   ...
//! 0xFF_FFFF_F000   top of the stack, which grows down
//! ```
//!
//! Only anonymous memory (zero-filled, not backed by a file) and the screen (`screen.rs`) can
//! be mapped. Addresses given
//! back with `munmap` are not used again; there is plenty of address space. All the memory
//! goes back to the system when the program ends, with the rest of its address space.

use alloc::vec::Vec;

use x86_64::structures::paging::PageTableFlags;

use crate::{
    drivers::display::framebuffer,
    memory::mem,
    process::{self, AddressSpace, USER_VIRT_BASE, USER_VIRT_END},
    scheduler,
    sync::IrqMutex,
};

use super::{screen, user::SysResult, EINVAL, ENODEV, ENOMEM};

const PAGE: u64 = 4096;
/// How far the heap may grow.
const BRK_MAX: u64 = 1 << 30;
/// Where mmap'ed memory starts: 256 GiB into user space, far from the heap and the stack.
const MMAP_BASE: u64 = USER_VIRT_BASE + 0x40_0000_0000;
/// mmap stops here, well below the stack.
const MMAP_END: u64 = USER_VIRT_BASE + 0x7F_0000_0000;

// mmap() arguments (from the Linux <sys/mman.h>).
const PROT_READ: u64 = 0x1;
const PROT_WRITE: u64 = 0x2;
const PROT_EXEC: u64 = 0x4;
const MAP_FIXED: u64 = 0x10;
const MAP_ANONYMOUS: u64 = 0x20;

/// The memory state of one process.
struct ProcessMemory {
    pid: u16,
    /// Where the heap starts: the end of the program.
    brk_start: u64,
    /// The current end of the heap (what `brk` returns).
    brk: u64,
    /// The next free address for `mmap`.
    mmap_next: u64,
}

static TABLES: IrqMutex<Vec<ProcessMemory>> = IrqMutex::new(Vec::new());

/// Forget the memory state of a process that ended (its pages are freed with its address
/// space).
pub fn release_process(pid: u16) {
    TABLES.lock().retain(|table| table.pid != pid);
}

/// Run `f` on the current process's state, making it on first use.
fn with_state<R>(f: impl FnOnce(&mut ProcessMemory) -> R) -> R {
    let pid = process::get_current_pid().unwrap_or(0);
    let program_end = process::current_program_end().unwrap_or(USER_VIRT_BASE);
    let mut tables = TABLES.lock();
    let index = match tables.iter().position(|table| table.pid == pid) {
        Some(index) => index,
        None => {
            tables.push(ProcessMemory {
                pid,
                brk_start: program_end,
                brk: program_end,
                mmap_next: MMAP_BASE,
            });
            tables.len() - 1
        }
    };
    f(&mut tables[index])
}

/// `brk(addr)`: move the end of the heap to `addr` and return the new end. `brk(0)` asks where
/// it is now. On failure the old end comes back unchanged; that is how libc learns of it.
pub fn brk(addr: u64) -> SysResult<i64> {
    let (start, current) = with_state(|state| (state.brk_start, state.brk));
    if addr < start || addr > start + BRK_MAX {
        return Ok(current as i64);
    }
    let old_top = align_up(current);
    let new_top = align_up(addr);
    if new_top > old_top {
        let flags = PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;
        if map_range(old_top, new_top, flags).is_err() {
            return Ok(current as i64);
        }
    } else if new_top < old_top {
        unmap_range(new_top, old_top);
    }
    with_state(|state| state.brk = addr);
    Ok(addr as i64)
}

/// `mmap(addr, length, prot, flags, fd, offset)`: anonymous memory, or the screen. The address
/// hint is ignored, as Linux may do.
pub fn mmap(length: u64, prot: u64, flags: u64, fd: u64, offset: u64) -> SysResult<i64> {
    if flags & MAP_FIXED != 0 || length == 0 {
        return Err(EINVAL);
    }
    if flags & MAP_ANONYMOUS == 0 {
        return screen::mmap(fd, offset, length, page_flags(prot));
    }
    let size = align_up(length);
    let start = reserve(size)?;
    map_range(start, start + size, page_flags(prot))?;
    Ok(start as i64)
}

/// Map `length` bytes of device memory from physical address `phys` on.
pub(super) fn map_device(phys: u64, length: u64, flags: PageTableFlags) -> SysResult<i64> {
    if phys % PAGE != 0 {
        return Err(ENODEV);
    }
    let size = align_up(length);
    let start = reserve(size)?;
    let space = current_space()?;
    for offset in (0..size).step_by(PAGE as usize) {
        if space
            .map_device_user(start + offset, phys + offset, flags)
            .is_err()
        {
            unmap_range(start, start + offset);
            return Err(ENOMEM);
        }
    }
    Ok(start as i64)
}

/// Take the next `size` bytes of address space for `mmap`.
fn reserve(size: u64) -> SysResult<u64> {
    // One unmapped page after each block, so running off its end faults.
    with_state(|state| {
        let start = state.mmap_next;
        let next = start.checked_add(size)?.checked_add(PAGE)?;
        if next > MMAP_END {
            return None;
        }
        state.mmap_next = next;
        Some(start)
    })
    .ok_or(ENOMEM)
}

/// `munmap(addr, length)`: give mmap'ed memory back.
pub fn munmap(addr: u64, length: u64) -> SysResult<i64> {
    if addr % PAGE != 0 || length == 0 {
        return Err(EINVAL);
    }
    let end = addr.checked_add(align_up(length)).ok_or(EINVAL)?;
    if addr < MMAP_BASE || end > MMAP_END {
        return Err(EINVAL); // only mmap'ed memory, not the program or its stack
    }
    unmap_range(addr, end);
    Ok(0)
}

/// `mprotect(addr, length, prot)`: change what the program may do with its pages: read,
/// write, execute. Every page in the range must be mapped (else -ENOMEM, as on Linux).
pub fn mprotect(addr: u64, length: u64, prot: u64) -> SysResult<i64> {
    if addr % PAGE != 0 {
        return Err(EINVAL);
    }
    let end = addr.checked_add(align_up(length)).ok_or(ENOMEM)?;
    if addr < USER_VIRT_BASE || end > USER_VIRT_END {
        return Err(ENOMEM);
    }
    let mut flags = page_flags(prot);
    if prot & (PROT_READ | PROT_WRITE | PROT_EXEC) != 0 {
        flags |= PageTableFlags::USER_ACCESSIBLE;
    } // PROT_NONE: kernel-only, so any access from the program faults
    let space = current_space()?;
    let mut page = addr;
    while page < end {
        if !mem::update_flags_in_space(space.cr3_frame(), page, flags) {
            return Err(ENOMEM);
        }
        page += PAGE;
    }
    Ok(0)
}

/// Page table flags for `prot` (without USER_ACCESSIBLE).
fn page_flags(prot: u64) -> PageTableFlags {
    let mut flags = PageTableFlags::empty();
    if prot & PROT_WRITE != 0 {
        flags |= PageTableFlags::WRITABLE;
    }
    if prot & PROT_EXEC == 0 {
        flags |= PageTableFlags::NO_EXECUTE;
    }
    flags
}

fn current_space() -> SysResult<AddressSpace> {
    scheduler::current_process_handle()
        .map(|handle| handle.address_space())
        .ok_or(ENOMEM)
}

/// Map fresh zeroed pages for `[start, end)`. If memory runs out, the pages mapped so far are
/// given back.
fn map_range(start: u64, end: u64, flags: PageTableFlags) -> SysResult<()> {
    let space = current_space()?;
    let mut page = start;
    while page < end {
        if space.map_zeroed_user(page, flags).is_err() {
            unmap_range(start, page);
            return Err(ENOMEM);
        }
        page += PAGE;
    }
    Ok(())
}

/// Unmap the pages of `[start, end)` that are mapped and free their frames.
fn unmap_range(start: u64, end: u64) {
    let Ok(space) = current_space() else {
        return;
    };
    let mut page = start;
    while page < end {
        if let Some(frame) = mem::unmap_in_space(space.cr3_frame(), page) {
            if !framebuffer::contains(frame.start_address().as_u64()) {
                mem::free_frame(frame);
            }
        }
        page += PAGE;
    }
}

pub(super) fn align_up(value: u64) -> u64 {
    (value + PAGE - 1) & !(PAGE - 1)
}
