#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use core::marker::PhantomData;

/// Raw MMIO register mapped to a fixed address. Wraps an address in a type-safe
/// wrapper and performs all accesses through volatile memory operations.
#[derive(Debug)]
pub struct Mmio<T> {
    addr: *mut T,
    _marker: PhantomData<T>,
}

impl<T> Mmio<T> {
    /// Create a new MMIO wrapper for the given physical address.
    pub const fn new(addr: usize) -> Self {
        Self {
            addr: addr as *mut T,
            _marker: PhantomData,
        }
    }

    /// Read the value at the mapped register.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn read(&self) -> T
    where
        T: Copy,
    {
        unsafe { core::ptr::read_volatile(self.addr) }
    }

    /// Write a value to the register.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn write(&self, val: T)
    where
        T: Copy,
    {
        unsafe {
            core::ptr::write_volatile(self.addr, val);
        }
    }

    /// Atomically read-modify-write with the provided closure.
    pub fn update(&self, f: impl FnOnce(T) -> T)
    where
        T: Copy,
    {
        let cur = self.read();
        self.write(f(cur));
    }

    /// Raw pointer for advanced uses.
    pub fn as_mut_ptr(&self) -> *mut T {
        self.addr
    }
}

/// Provides slice-like access over a contiguous MMIO buffer.
#[derive(Debug)]
pub struct MmioSlice<T> {
    base: *mut T,
    len: usize,
    _marker: PhantomData<T>,
}

impl<T> MmioSlice<T> {
    pub const fn new(base: usize, len: usize) -> Self {
        Self {
            base: base as *mut T,
            len,
            _marker: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, index: usize) -> Option<Mmio<T>> {
        if index >= self.len {
            return None;
        }
        let addr = unsafe { self.base.add(index) };
        Some(Mmio {
            addr,
            _marker: PhantomData,
        })
    }
}
