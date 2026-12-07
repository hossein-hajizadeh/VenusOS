#![allow(dead_code)] // driver/helper API: not every function has a caller yet

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use x86_64::instructions::port::Port;

use crate::{trace_info, trace_warn};

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static mut DEVICES: Option<Vec<PciDevice>> = None;
static EMPTY: [PciDevice; 0] = [];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciAddress {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

impl PciAddress {
    pub const fn new(bus: u8, device: u8, function: u8) -> Self {
        Self {
            bus,
            device,
            function,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PciDevice {
    pub address: PciAddress,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub revision: u8,
    pub header_type: u8,
    pub bars: [u32; 6],
    pub interrupt_line: u8,
    pub interrupt_pin: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PciBar {
    Memory32 { addr: u32, prefetchable: bool },
    Memory64 { addr: u64, prefetchable: bool },
    Io { port: u16 },
    Unused,
}

impl PciBar {
    pub const fn slots(&self) -> usize {
        match self {
            PciBar::Memory64 { .. } => 2,
            _ => 1,
        }
    }
}

impl PciDevice {
    pub fn enable_bus_mastering(&self) {
        let mut command = unsafe { read_config_u16(self.address, 0x04) };
        if command & 0x0004 == 0 {
            command |= 0x0004;
            unsafe {
                write_config_u16(self.address, 0x04, command);
            }
        }
    }

    pub fn bar(&self, index: usize) -> PciBar {
        if index >= self.bars.len() {
            return PciBar::Unused;
        }
        let raw = self.bars[index];
        if raw == 0 {
            return PciBar::Unused;
        }
        if raw & 0x1 == 1 {
            return PciBar::Io {
                port: (raw & !0x3) as u16,
            };
        }
        let prefetchable = raw & 0x8 != 0;
        match (raw >> 1) & 0x3 {
            0 | 1 => PciBar::Memory32 {
                addr: raw & 0xFFFF_FFF0,
                prefetchable,
            },
            2 => {
                let upper = if index + 1 < self.bars.len() {
                    self.bars[index + 1] as u64
                } else {
                    0
                };
                let lower = (raw & 0xFFFF_FFF0) as u64;
                PciBar::Memory64 {
                    addr: (upper << 32) | lower,
                    prefetchable,
                }
            }
            _ => PciBar::Unused,
        }
    }

    pub fn bars(&self) -> &[u32; 6] {
        &self.bars
    }

    pub fn read_config_u32(&self, offset: u8) -> u32 {
        let aligned = offset & 0xFC;
        unsafe { read_config_u32(self.address, aligned) }
    }

    pub fn read_config_u16(&self, offset: u8) -> u16 {
        unsafe { read_config_u16(self.address, offset) }
    }

    pub fn read_config_u8(&self, offset: u8) -> u8 {
        unsafe { read_config_u8(self.address, offset) }
    }

    pub fn write_config_u32(&self, offset: u8, value: u32) {
        let aligned = offset & 0xFC;
        unsafe { write_config_u32(self.address, aligned, value) }
    }

    pub fn write_config_u16(&self, offset: u8, value: u16) {
        unsafe { write_config_u16(self.address, offset, value) }
    }

    pub fn write_config_u8(&self, offset: u8, value: u8) {
        let aligned = offset & !0x3;
        let shift = ((offset & 0x3) as u32) * 8;
        let mask = !(0xFFu32 << shift);
        let orig = unsafe { read_config_u32(self.address, aligned) };
        let new_val = (orig & mask) | ((value as u32) << shift);
        unsafe {
            write_config_u32(self.address, aligned, new_val);
        }
    }

    fn find_capability(&self, cap_id: u8) -> Option<u8> {
        let status = self.read_config_u16(0x06);
        if status & (1 << 4) == 0 {
            return None;
        }
        let mut ptr = self.read_config_u8(0x34) & 0xFC;
        for _ in 0..48 {
            if ptr == 0 {
                return None;
            }
            let cur_id = self.read_config_u8(ptr);
            if cur_id == cap_id {
                return Some(ptr);
            }
            ptr = self.read_config_u8(ptr + 1) & 0xFC;
        }
        None
    }

    pub fn enable_msi(&self, vector: u8, dest_id: u8) -> bool {
        let cap_ptr = match self.find_capability(0x05) {
            Some(ptr) => ptr,
            None => return false,
        };

        let msg_addr = 0xFEE0_0000u64 | ((dest_id as u64) << 12);
        let mut control = self.read_config_u16(cap_ptr + 2);
        let is_64bit = control & (1 << 7) != 0;

        self.write_config_u32(cap_ptr + 4, msg_addr as u32);
        if is_64bit {
            self.write_config_u32(cap_ptr + 8, (msg_addr >> 32) as u32);
            self.write_config_u16(cap_ptr + 12, vector as u16);
        } else {
            self.write_config_u16(cap_ptr + 8, vector as u16);
        }

        control &= !(0x7 << 4);
        control |= 1;
        self.write_config_u16(cap_ptr + 2, control);
        true
    }

    pub fn enable_msix(&self, vector: u8, dest_id: u8) -> bool {
        let cap_ptr = match self.find_capability(0x11) {
            Some(ptr) => ptr,
            None => return false,
        };

        let control = self.read_config_u16(cap_ptr + 2);
        let table_info = self.read_config_u32(cap_ptr + 4);
        let bir = (table_info & 0x7) as usize;
        let table_offset = (table_info & !0x7) as u64;

        let base = match self.bar(bir) {
            PciBar::Memory32 { addr, .. } => addr as u64,
            PciBar::Memory64 { addr, .. } => addr,
            _ => return false,
        };
        let table_addr = base + table_offset;

        let msg_addr = 0xFEE0_0000u64 | ((dest_id as u64) << 12);
        unsafe {
            let entry = table_addr as *mut u32;
            core::ptr::write_volatile(entry, msg_addr as u32);
            core::ptr::write_volatile(entry.add(1), (msg_addr >> 32) as u32);
            core::ptr::write_volatile(entry.add(2), vector as u32);
            core::ptr::write_volatile(entry.add(3), 0);
        }

        let mut new_control = control & !(1 << 14);
        new_control |= 1 << 15;
        self.write_config_u16(cap_ptr + 2, new_control);
        true
    }
}

pub fn init() {
    if INITIALIZED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let devices = enumerate_devices();
    let total = devices.len();
    if total == 0 {
        trace_warn!("[PCI] no devices enumerated - PCI access disabled?");
    } else {
        trace_info!("[PCI] enumerated {} devices", total);
        log_pci_devices(&devices);
    }
    unsafe {
        DEVICES = Some(devices);
    }
}

pub fn devices() -> &'static [PciDevice] {
    unsafe {
        if DEVICES.is_none() {
            // Allow callers to access the device list without calling init explicitly.
            init();
        }
        DEVICES.as_ref().map(|vec| vec.as_slice()).unwrap_or(&EMPTY)
    }
}

fn enumerate_devices() -> Vec<PciDevice> {
    let mut devices = Vec::new();
    for bus in 0u16..=255 {
        for device in 0u16..32 {
            scan_device(bus as u8, device as u8, &mut devices);
        }
    }
    devices
}

fn log_pci_devices(devices: &[PciDevice]) {
    for device in devices {
        if device.vendor_id == 0x15AD && device.device_id == 0x07A0 {
            // VMware PCI bridges are noisy; skip logging to reduce spam.
            continue;
        }
        trace_info!(
            "[PCI] {:02X}:{:02X}.{} vid={:04X} did={:04X} class={:02X} sub={:02X} prog_if={:02X} rev={:02X} header={:02X} irq_line={:02X} irq_pin={:02X}",
            device.address.bus,
            device.address.device,
            device.address.function,
            device.vendor_id,
            device.device_id,
            device.class_code,
            device.subclass,
            device.prog_if,
            device.revision,
            device.header_type,
            device.interrupt_line,
            device.interrupt_pin
        );
        for (idx, raw) in device.bars.iter().enumerate() {
            if *raw == 0 {
                continue;
            }
            match device.bar(idx) {
                PciBar::Io { port } => {
                    trace_info!(
                        "[PCI] {:02X}:{:02X}.{} bar{} io=0x{:04X}",
                        device.address.bus,
                        device.address.device,
                        device.address.function,
                        idx,
                        port
                    );
                }
                PciBar::Memory32 { addr, prefetchable } => {
                    trace_info!(
                        "[PCI] {:02X}:{:02X}.{} bar{} mmio32=0x{:08X} prefetch={}",
                        device.address.bus,
                        device.address.device,
                        device.address.function,
                        idx,
                        addr,
                        prefetchable
                    );
                }
                PciBar::Memory64 { addr, prefetchable } => {
                    trace_info!(
                        "[PCI] {:02X}:{:02X}.{} bar{} mmio64=0x{:016X} prefetch={}",
                        device.address.bus,
                        device.address.device,
                        device.address.function,
                        idx,
                        addr,
                        prefetchable
                    );
                }
                PciBar::Unused => {}
            }
        }
    }
}

fn scan_device(bus: u8, device: u8, out: &mut Vec<PciDevice>) {
    let addr = PciAddress::new(bus, device, 0);
    let vendor_id = unsafe { read_config_u16(addr, 0x00) };
    if vendor_id == 0xFFFF {
        return;
    }
    scan_function(addr, out);

    let header = unsafe { read_config_u8(addr, 0x0E) };
    if header & 0x80 != 0 {
        for function in 1..8 {
            scan_function(PciAddress::new(bus, device, function), out);
        }
    }
}

fn scan_function(address: PciAddress, out: &mut Vec<PciDevice>) {
    let vendor_id = unsafe { read_config_u16(address, 0x00) };
    if vendor_id == 0xFFFF {
        return;
    }
    let device_id = unsafe { read_config_u16(address, 0x02) };
    let class_reg = unsafe { read_config_u32(address, 0x08) };
    let class_code = (class_reg >> 24) as u8;
    let subclass = (class_reg >> 16) as u8;
    let prog_if = (class_reg >> 8) as u8;
    let revision = class_reg as u8;
    let header_reg = unsafe { read_config_u32(address, 0x0C) };
    let header_type = ((header_reg >> 16) & 0xFF) as u8;

    let mut bars = [0u32; 6];
    let bar_slots = match header_type & 0x7F {
        0x00 => 6,
        0x01 => 2,
        _ => 0,
    };
    for idx in 0..bar_slots {
        let offset = 0x10 + (idx as u8) * 4;
        bars[idx] = unsafe { read_config_u32(address, offset) };
    }

    let interrupt_line = unsafe { read_config_u8(address, 0x3C) };
    let interrupt_pin = unsafe { read_config_u8(address, 0x3D) };

    out.push(PciDevice {
        address,
        vendor_id,
        device_id,
        class_code,
        subclass,
        prog_if,
        revision,
        header_type,
        bars,
        interrupt_line,
        interrupt_pin,
    });
}

unsafe fn write_config_u16(address: PciAddress, offset: u8, value: u16) {
    let aligned = offset & !0x3;
    let shift = ((offset & 0x3) as u32) * 8;
    let mask = !(0xFFFFu32 << shift);
    let orig = read_config_u32(address, aligned);
    let new_val = (orig & mask) | ((value as u32) << shift);
    write_config_u32(address, aligned, new_val);
}

unsafe fn read_config_u8(address: PciAddress, offset: u8) -> u8 {
    let aligned = offset & !0x3;
    let value = read_config_u32(address, aligned);
    let shift = ((offset & 0x3) * 8) as u32;
    ((value >> shift) & 0xFF) as u8
}

unsafe fn read_config_u16(address: PciAddress, offset: u8) -> u16 {
    let aligned = offset & !0x3;
    let value = read_config_u32(address, aligned);
    let shift = ((offset & 0x3) * 8) as u32;
    ((value >> shift) & 0xFFFF) as u16
}

unsafe fn read_config_u32(address: PciAddress, offset: u8) -> u32 {
    let aligned = offset & !0x3;
    let addr_value = 0x8000_0000u32
        | ((address.bus as u32) << 16)
        | ((address.device as u32) << 11)
        | ((address.function as u32) << 8)
        | (aligned as u32);
    let mut address_port = Port::<u32>::new(CONFIG_ADDRESS);
    let mut data_port = Port::<u32>::new(CONFIG_DATA);
    address_port.write(addr_value);
    data_port.read()
}

unsafe fn write_config_u32(address: PciAddress, offset: u8, value: u32) {
    let aligned = offset & !0x3;
    let addr_value = 0x8000_0000u32
        | ((address.bus as u32) << 16)
        | ((address.device as u32) << 11)
        | ((address.function as u32) << 8)
        | (aligned as u32);
    let mut address_port = Port::<u32>::new(CONFIG_ADDRESS);
    let mut data_port = Port::<u32>::new(CONFIG_DATA);
    address_port.write(addr_value);
    data_port.write(value);
}
