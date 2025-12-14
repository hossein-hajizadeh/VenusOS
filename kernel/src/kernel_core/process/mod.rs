use core::{
    ptr,
    sync::atomic::{AtomicU16, Ordering},
};

use x86_64::{
    registers::control::Cr3,
    structures::paging::{PageSize, PageTable, PageTableFlags, PhysFrame, Size4KiB},
};

use spin::Mutex;

use alloc::format;

use crate::kernel_core::memory::mem::{self, VmError};
use crate::trace_info;

pub mod user_entry;
pub mod user_processes;

#[derive(Clone, Copy, Debug)]
pub struct AddressSpace {
    root: PhysFrame,
}

pub const DEFAULT_USER_STACK_SIZE: u64 = 0x4000;
pub const DEFAULT_USER_STACK_TOP: u64 = 0x0000_0000_8000_0000;
const KERNEL_PML4_BASE: usize = 256;
const PML4_ENTRIES: usize = 512;
const MAX_PROCESSES: usize = 32;
static NEXT_PID: AtomicU16 = AtomicU16::new(1);
static KERNEL_PROCESS_ID: AtomicU16 = AtomicU16::new(0);
static PROCESS_TABLE: Mutex<[Option<ProcessRecord>; MAX_PROCESSES]> =
    Mutex::new([None; MAX_PROCESSES]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcessState {
    Running,
    Finished,
}

#[derive(Clone, Copy)]
struct ProcessRecord {
    id: ProcessId,
    address_space: AddressSpace,
    state: ProcessState,
    exit_status: Option<ExitStatus>,
}

#[derive(Debug)]
pub enum AddressSpaceError {
    FrameExhausted,
    MapFailed,
}

#[derive(Debug)]
pub enum ProcessError {
    TableFull,
    InvalidExitCode,
    ProcessNotFound,
    FrameExhausted,
    MapFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitStatus(pub i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessId(u16);

#[derive(Clone, Copy, Debug)]
pub struct ProcessHandle {
    id: ProcessId,
}

impl AddressSpace {
    pub fn kernel() -> Self {
        let (frame, _) = Cr3::read();
        Self { root: frame }
    }

    pub fn new_from_current() -> Result<Self, AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        unsafe {
            clone_active_root(frame);
        }
        Ok(Self { root: frame })
    }

    pub fn new_user() -> Result<Self, AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        mem::zero_frame(frame);
        unsafe {
            inherit_kernel_half(frame);
        }
        Ok(Self { root: frame })
    }

    pub fn cr3_frame(&self) -> PhysFrame {
        self.root
    }

    pub fn map_zeroed_user(
        &self,
        virt_addr: u64,
        flags: PageTableFlags,
    ) -> Result<(), AddressSpaceError> {
        let frame = mem::allocate_frame().ok_or(AddressSpaceError::FrameExhausted)?;
        mem::zero_frame(frame);
        let mut combined = flags | PageTableFlags::USER_ACCESSIBLE;
        combined |= PageTableFlags::PRESENT;
        mem::map_frame_in_space(self.root, virt_addr, frame, combined)
            .map_err(AddressSpaceError::from)
    }

    pub fn map_user_stack(&self, size_bytes: u64, top: u64) -> Result<u64, AddressSpaceError> {
        if size_bytes == 0 {
            return Ok(top);
        }
        let page_size = Size4KiB::SIZE as u64;
        let pages = (size_bytes + page_size - 1) / page_size;
        let mut current_top = top;
        for _ in 0..pages {
            current_top = current_top
                .checked_sub(Size4KiB::SIZE)
                .ok_or(AddressSpaceError::MapFailed)?;
            self.map_zeroed_user(
                current_top,
                PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            )?;
        }
        Ok(current_top)
    }
}

unsafe fn clone_active_root(target: PhysFrame) {
    let src = active_root_table() as *const PageTable;
    let dst = pml4_ptr(target);
    ptr::copy_nonoverlapping(src, dst, 1);
}

impl From<VmError> for AddressSpaceError {
    fn from(_: VmError) -> Self {
        AddressSpaceError::MapFailed
    }
}

unsafe fn inherit_kernel_half(target: PhysFrame) {
    let src = active_root_table();
    let dst = &mut *pml4_ptr(target);
    for entry in KERNEL_PML4_BASE..PML4_ENTRIES {
        dst[entry] = src[entry].clone();
    }
}

unsafe fn active_root_table() -> &'static PageTable {
    &*(pml4_ptr(active_cr3_frame()))
}

fn active_cr3_frame() -> PhysFrame {
    let (frame, _) = Cr3::read();
    frame
}

fn pml4_ptr(frame: PhysFrame) -> *mut PageTable {
    frame.start_address().as_u64() as *mut PageTable
}

impl ProcessId {
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }
}

impl ProcessHandle {
    pub const fn new(id: ProcessId) -> Self {
        Self { id }
    }

    pub const fn id(self) -> ProcessId {
        self.id
    }

    pub fn address_space(self) -> AddressSpace {
        lookup(self.id)
            .map(|record| record.address_space)
            .expect("process missing")
    }
}

pub fn create_process(space: AddressSpace) -> Result<ProcessHandle, ProcessError> {
    let pid = next_pid();
    let mut table = PROCESS_TABLE.lock();
    for slot in table.iter_mut() {
        if slot.is_none() {
            *slot = Some(ProcessRecord {
                id: pid,
                address_space: space,
                state: ProcessState::Running,
                exit_status: None,
            });
            return Ok(ProcessHandle::new(pid));
        }
    }
    Err(ProcessError::TableFull)
}

pub fn kernel_process() -> ProcessHandle {
    let cached = KERNEL_PROCESS_ID.load(Ordering::Acquire);
    if cached != 0 {
        return ProcessHandle::new(ProcessId::new(cached));
    }
    let handle = create_process(AddressSpace::kernel()).expect("no slot for kernel process");
    KERNEL_PROCESS_ID.store(handle.id().raw(), Ordering::Release);
    handle
}

fn lookup(id: ProcessId) -> Option<ProcessRecord> {
    let table = PROCESS_TABLE.lock();
    for record in table.iter().flatten() {
        if record.id == id {
            return Some(*record);
        }
    }
    None
}

fn next_pid() -> ProcessId {
    let raw = NEXT_PID.fetch_add(1, Ordering::SeqCst);
    ProcessId::new(raw)
}

fn get_current_process() -> Option<ProcessHandle> {
    use x86_64::registers::control::Cr3;

    let (current_frame, _) = Cr3::read();
    let table = PROCESS_TABLE.lock();
    for record in table.iter().flatten() {
        if record.address_space.cr3_frame() == current_frame {
            return Some(ProcessHandle::new(record.id));
        }
    }
    None
}

/// Get the current process ID
pub fn get_current_pid() -> Option<u16> {
    get_current_process().map(|handle| handle.id().raw())
}

/// Create a new user process with the given entry point

pub fn create_user_process(_entry_point: fn()) -> Result<ProcessHandle, ProcessError> {
    // Create a new user address space
    let address_space = AddressSpace::new_user().map_err(|_| ProcessError::FrameExhausted)?;

    // Map user stack
    let stack_top = address_space
        .map_user_stack(DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP)
        .map_err(|_| ProcessError::MapFailed)?;

    trace_info!(
        "[PROCESS] Creating user process with stack top: {:#x}",
        stack_top
    );

    // Create the process record
    let process_handle = create_process(address_space)?;

    // Store entry point information (for now we'll need to handle this differently)

    Ok(process_handle)
}

fn update_process_state(
    id: ProcessId,
    new_state: ProcessState,
    exit_code: Option<ExitStatus>,
) -> Result<(), ProcessError> {
    let mut table = PROCESS_TABLE.lock();
    for record in table.iter_mut() {
        if let Some(proc) = record {
            if proc.id == id {
                proc.state = new_state;
                proc.exit_status = exit_code;
                return Ok(());
            }
        }
    }
    Err(ProcessError::ProcessNotFound)
}

fn remove_process(id: ProcessId) -> Result<(), ProcessError> {
    let mut table = PROCESS_TABLE.lock();
    for record in table.iter_mut() {
        if let Some(proc) = record {
            if proc.id == id {
                *record = None;
                return Ok(());
            }
        }
    }
    Err(ProcessError::ProcessNotFound)
}

/// Main process exit function - never returns
pub fn process_exit(exit_code: i32) -> ! {
    let current_process = match get_current_process() {
        Some(proc) => proc,
        None => {
            // If we can't find current process, just halt
            crate::trace_error!("[PROCESS] Failed to get current process for exit");
            halt_forever();
        }
    };

    let exit_status = ExitStatus(exit_code);
    crate::trace_info!(
        "[PROCESS] Process {} exiting with code {}",
        current_process.id().raw(),
        exit_code
    );

    // Update process state to finished
    if let Err(err) = update_process_state(
        current_process.id(),
        ProcessState::Finished,
        Some(exit_status),
    ) {
        crate::trace_error!("[PROCESS] Failed to update process state: {:?}", err);
    }

    // Clean up process resources
    cleanup_process_resources(current_process.id());

    // Notify scheduler that this process has finished
    crate::kernel_core::scheduler::finish_current();

    // This should never be reached
    halt_forever();
}

fn cleanup_process_resources(process_id: ProcessId) {
    // Clean up address space
    if let Err(err) = cleanup_address_space(process_id) {
        crate::trace_warn!(
            "[PROCESS] Failed to cleanup address space for process {}: {:?}",
            process_id.raw(),
            err
        );
    }

    // TODO: Add more cleanup when we have file descriptors, IPC, etc.
}

fn cleanup_address_space(process_id: ProcessId) -> Result<(), ProcessError> {
    let table = PROCESS_TABLE.lock();
    for record in table.iter().flatten() {
        if record.id == process_id {
            // For now, we don't have a way to free the page table frames
            crate::trace_info!(
                "[PROCESS] Cleaning up address space for process {}",
                process_id.raw()
            );
            break;
        }
    }
    Ok(())
}

fn halt_forever() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt");
        }
    }
}

/// Get all active processes for debugging
pub fn get_all_processes() -> alloc::vec::Vec<ProcessInfo> {
    let mut processes = alloc::vec::Vec::new();
    let table = PROCESS_TABLE.lock();

    for record in table.iter().flatten() {
        if record.state == ProcessState::Running {
            processes.push(ProcessInfo {
                pid: record.id.raw(),
                state_ptr: &record.state as *const ProcessState,
                exit_code: record.exit_status.map(|e| e.0),
                is_user_space: record.address_space.cr3_frame() != Cr3::read().0,
            });
        }
    }

    processes
}

/// Kill a process by PID
pub fn kill_process(pid: u16) -> Result<(), ProcessError> {
    let mut table = PROCESS_TABLE.lock();
    for record in table.iter_mut() {
        if let Some(proc) = record {
            if proc.id.raw() == pid {
                if proc.state == ProcessState::Finished {
                    return Err(ProcessError::ProcessNotFound);
                }

                proc.state = ProcessState::Finished;
                proc.exit_status = Some(ExitStatus(-1)); // SIGTERM

                // Notify scheduler to clean up the process
                crate::kernel_core::scheduler::kill_task_by_pid(pid);

                crate::trace_info!("[PROCESS] Process {} killed successfully", pid);
                return Ok(());
            }
        }
    }
    Err(ProcessError::ProcessNotFound)
}

/// Process information for debugging
#[derive(Clone, Copy)]
pub struct ProcessInfo {
    pub pid: u16,
    pub state_ptr: *const ProcessState,
    pub exit_code: Option<i32>,
    pub is_user_space: bool,
}

impl ProcessInfo {
    /// Get state name as string
    pub fn get_state_name(&self) -> &'static str {
        unsafe {
            match *self.state_ptr {
                ProcessState::Running => "Running",
                ProcessState::Finished => "Finished",
            }
        }
    }

    /// Get process type as string
    pub fn get_type_name(&self) -> &'static str {
        if self.is_user_space {
            "User"
        } else {
            "Kernel"
        }
    }
}
