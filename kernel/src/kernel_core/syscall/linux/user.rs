//! Reading and writing a program's memory from a system call.
//!
//! A pointer from a program is checked before the kernel touches it: it must lie in user space
//! and every page must be mapped for the user (and writable, to write). A bad pointer gives
//! -EFAULT instead of a page fault inside the kernel.

use alloc::{string::String, vec::Vec};
use core::slice;

use x86_64::{registers::control::Cr3, structures::paging::PageTableFlags};

use crate::kernel_core::{
    memory::mem,
    process::{AddressSpace, USER_VIRT_BASE, USER_VIRT_END},
};

use super::{EFAULT, EINVAL, ENAMETOOLONG};

pub type SysResult<T> = core::result::Result<T, i64>;

/// The longest path a program may pass.
const PATH_MAX: usize = 1024;

pub fn bytes<'a>(addr: u64, len: u64) -> SysResult<&'a [u8]> {
    check_range(addr, len, false)?;
    if len == 0 {
        return Ok(&[]);
    }
    Ok(unsafe { slice::from_raw_parts(addr as *const u8, len as usize) })
}

pub fn bytes_mut<'a>(addr: u64, len: u64) -> SysResult<&'a mut [u8]> {
    check_range(addr, len, true)?;
    if len == 0 {
        return Ok(&mut []);
    }
    Ok(unsafe { slice::from_raw_parts_mut(addr as *mut u8, len as usize) })
}

/// A C string (ending in a 0 byte) holding a path.
pub fn path(addr: u64) -> SysResult<String> {
    let mut out = Vec::new();
    let mut at = addr;
    loop {
        let byte = bytes(at, 1)?[0];
        if byte == 0 {
            break;
        }
        if out.len() == PATH_MAX {
            return Err(ENAMETOOLONG);
        }
        out.push(byte);
        at += 1;
    }
    String::from_utf8(out).map_err(|_| EINVAL)
}

/// The (address, length) pairs of an `iovec` array, as `readv` and `writev` take it:
/// `struct iovec { void *iov_base; size_t iov_len; }`.
pub fn iovecs(iov: u64, count: u64) -> SysResult<Vec<(u64, u64)>> {
    if count > 1024 {
        return Err(EINVAL);
    }
    let table = bytes(iov, count * 16)?;
    Ok(table
        .chunks_exact(16)
        .map(|entry| {
            let base = u64::from_le_bytes(entry[..8].try_into().unwrap_or_default());
            let len = u64::from_le_bytes(entry[8..].try_into().unwrap_or_default());
            (base, len)
        })
        .collect())
}

fn check_range(addr: u64, len: u64, write: bool) -> SysResult<()> {
    if len == 0 {
        return Ok(());
    }
    let end = addr.checked_add(len).ok_or(EFAULT)?;
    if addr < USER_VIRT_BASE || end > USER_VIRT_END {
        return Err(EFAULT);
    }
    let (root, _) = Cr3::read();
    let mut needed = PageTableFlags::USER_ACCESSIBLE;
    if write {
        needed |= PageTableFlags::WRITABLE;
    }
    let mut page = addr & !0xFFF;
    while page < end {
        match mem::translate_in_space(root, page) {
            Some((_, flags)) if flags.contains(needed) => {}
            // A buffer on a part of the stack the program has not touched yet.
            None if AddressSpace::grow_stack(page) => {}
            _ => return Err(EFAULT),
        }
        page += 0x1000;
    }
    Ok(())
}
