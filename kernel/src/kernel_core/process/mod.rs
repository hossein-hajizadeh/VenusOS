use crate::libs::utils::IrqMutex;
use core::sync::atomic::{AtomicU16, Ordering};
use x86_64::{registers::control::Cr3, VirtAddr};

use crate::trace_info;

pub mod address_space;
pub mod apps;
pub mod bundled_apps;
pub mod elf;
pub mod types;
pub mod user_processes_test;

use crate::kernel_core::scheduler::{self, TaskId};
pub use address_space::{
    AddressSpace, AddressSpaceError, DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP,
    USER_VIRT_BASE, USER_VIRT_END,
};
pub use types::{ExitStatus, ProcessError, ProcessId, ProcessInfo, ProcessState};

const MAX_PROCESSES: usize = 32;
static NEXT_PID: AtomicU16 = AtomicU16::new(1);
static KERNEL_PROCESS_ID: AtomicU16 = AtomicU16::new(0);
static PROCESS_TABLE: IrqMutex<[Option<ProcessRecord>; MAX_PROCESSES]> =
    IrqMutex::new([None; MAX_PROCESSES]);

#[derive(Clone, Copy)]
struct ProcessRecord {
    id: ProcessId,
    address_space: AddressSpace,
    state: ProcessState,
    exit_status: Option<ExitStatus>,
    entry_point: Option<VirtAddr>,
    stack_pointer: Option<VirtAddr>,
    /// The first page above the loaded program (where its heap starts).
    program_end: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ProcessHandle {
    id: ProcessId,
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
                entry_point: None,
                stack_pointer: None,
                program_end: 0,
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

/// The name and starting folder of each user process: (pid, name, folder). Kept apart from
/// `ProcessRecord`, which is `Copy` and so cannot hold a `String`.
static DETAILS: IrqMutex<alloc::vec::Vec<(u16, alloc::string::String, alloc::string::String)>> =
    IrqMutex::new(alloc::vec::Vec::new());

/// A process's name (`argv[0]`) and the folder it started in (the shell's current folder
/// then), for `/proc` and for the C programs' current folder.
pub fn details(pid: u16) -> Option<(alloc::string::String, alloc::string::String)> {
    DETAILS
        .lock()
        .iter()
        .find(|(p, _, _)| *p == pid)
        .map(|(_, name, cwd)| (name.clone(), cwd.clone()))
}

/// The ids of the processes that are running.
pub fn running_pids() -> alloc::vec::Vec<u16> {
    let table = PROCESS_TABLE.lock();
    table
        .iter()
        .flatten()
        .filter(|record| record.state == ProcessState::Running)
        .map(|record| record.id.raw())
        .collect()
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

fn set_user_entry(
    id: ProcessId,
    entry: VirtAddr,
    stack: VirtAddr,
    program_end: u64,
) -> Result<(), ProcessError> {
    let mut table = PROCESS_TABLE.lock();
    for record in table.iter_mut() {
        if let Some(proc) = record {
            if proc.id == id {
                proc.entry_point = Some(entry);
                proc.stack_pointer = Some(stack);
                proc.program_end = program_end;
                return Ok(());
            }
        }
    }
    Err(ProcessError::ProcessNotFound)
}

fn user_entry_info(id: ProcessId) -> Option<(VirtAddr, VirtAddr)> {
    let table = PROCESS_TABLE.lock();
    for record in table.iter().flatten() {
        if record.id == id {
            if let (Some(entry), Some(stack)) = (record.entry_point, record.stack_pointer) {
                return Some((entry, stack));
            }
        }
    }
    None
}

/// The first page above the current process's program, where its heap starts.
pub fn current_program_end() -> Option<u64> {
    let id = get_current_process()?.id();
    lookup(id).map(|record| record.program_end)
}

fn next_pid() -> ProcessId {
    let raw = NEXT_PID.fetch_add(1, Ordering::SeqCst);
    ProcessId::new(raw)
}

fn get_current_process() -> Option<ProcessHandle> {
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

/// Information about a user process loaded from an ELF image.
pub struct LoadedUserProcess {
    pub handle: ProcessHandle,
    pub entry_point: VirtAddr,
    #[allow(dead_code)] // kept for debugging
    pub stack_pointer: VirtAddr,
}

/// Create a new user process by loading a 64-bit ELF image into a fresh address space.
/// `args` become the program's `argv` (`args[0]` is its name); `cwd` is the folder it starts
/// in.
pub fn create_user_process_from_elf(
    image: &[u8],
    args: &[&str],
    cwd: &str,
) -> Result<LoadedUserProcess, ProcessError> {
    use crate::kernel_core::execution::{initial_stack, load_elf_image, ElfLoadError};

    let address_space = AddressSpace::new_user().map_err(|_| ProcessError::FrameExhausted)?;

    address_space
        .map_user_stack(DEFAULT_USER_STACK_SIZE, DEFAULT_USER_STACK_TOP)
        .map_err(|_| ProcessError::MapFailed)?;

    let load_info = load_elf_image(&address_space, image).map_err(|err| match err {
        ElfLoadError::FrameExhausted => ProcessError::FrameExhausted,
        ElfLoadError::MapFailed => ProcessError::MapFailed,
        _ => ProcessError::InvalidImage,
    })?;

    // argc, argv, envp and the auxiliary vector, as a Linux program expects them.
    let stack = initial_stack::build(&address_space, DEFAULT_USER_STACK_TOP, args, &load_info)
        .map_err(|_| ProcessError::MapFailed)?;
    let stack = VirtAddr::new(stack);

    let handle = create_process(address_space)?;
    let name = args.first().copied().unwrap_or("?");
    DETAILS
        .lock()
        .push((handle.id().raw(), name.into(), cwd.into()));
    set_user_entry(handle.id(), load_info.entry, stack, load_info.end)
        .map_err(|_| ProcessError::ProcessNotFound)?;
    Ok(LoadedUserProcess {
        handle,
        entry_point: load_info.entry,
        stack_pointer: stack,
    })
}

/// Spawn a task that loads the ELF into user mode and begins execution (see
/// [`create_user_process_from_elf`] for `args` and `cwd`).
pub fn spawn_user_process_from_elf(
    image: &[u8],
    args: &[&str],
    cwd: &str,
) -> Result<(ProcessHandle, TaskId), ProcessError> {
    let loaded = create_user_process_from_elf(image, args, cwd)?;
    match scheduler::spawn_user(user_process_entry, loaded.handle) {
        Ok(task_id) => {
            crate::trace_info!(
                "[PROCESS] spawned user PID {} as task {}",
                loaded.handle.id().raw(),
                task_id.0
            );
            Ok((loaded.handle, task_id))
        }
        Err(_) => Err(ProcessError::TaskLimitReached),
    }
}

fn user_process_entry() {
    crate::trace_info!("[PROCESS] user_process_entry start");
    let handle = match scheduler::current_process_handle() {
        Some(proc) => proc,
        None => {
            crate::trace_warn!("[PROCESS] user task missing process handle");
            scheduler::finish_current();
        }
    };

    let (entry, stack) = match user_entry_info(handle.id()) {
        Some(info) => info,
        None => {
            crate::trace_warn!(
                "[PROCESS] no entry info for user process {}",
                handle.id().raw()
            );
            let _ = destroy_process(handle);
            scheduler::finish_current();
        }
    };

    crate::trace_info!(
        "[PROCESS] entering user process {} at {:#x}",
        handle.id().raw(),
        entry.as_u64()
    );

    crate::kernel_core::execution::enter_user_mode(entry, stack);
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

/// Forcefully remove a process record (primarily for testing/cleanup flows)
pub fn destroy_process(handle: ProcessHandle) -> Result<(), ProcessError> {
    remove_process(handle.id())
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

    // From here on the process must not be scheduled again: its page tables are about to go.
    x86_64::instructions::interrupts::disable();
    cleanup_process_resources(current_process.id());

    // Notify scheduler that this process has finished
    crate::kernel_core::scheduler::finish_current();
}

fn cleanup_process_resources(process_id: ProcessId) {
    // Files a C program left open (their data is already on the disk).
    crate::kernel_core::syscall::linux::release_process(process_id.raw());
    DETAILS
        .lock()
        .retain(|(pid, _, _)| *pid != process_id.raw());

    // Clean up address space
    if let Err(err) = cleanup_address_space(process_id) {
        crate::trace_warn!(
            "[PROCESS] Failed to cleanup address space for process {}: {:?}",
            process_id.raw(),
            err
        );
    }

    // Keep the exit code for `wait`, then free the slot: the table has a fixed size.
    if let Some(record) = lookup(process_id) {
        remember_exit(
            process_id,
            record.exit_status.map(|status| status.0).unwrap_or(0),
        );
    }
    if let Err(err) = remove_process(process_id) {
        crate::trace_warn!(
            "[PROCESS] Failed to remove process {}: {:?}",
            process_id.raw(),
            err
        );
    }
}

fn cleanup_address_space(process_id: ProcessId) -> Result<(), ProcessError> {
    let space = lookup(process_id)
        .map(|record| record.address_space)
        .ok_or(ProcessError::ProcessNotFound)?;
    // We are still running on this process's page tables; switch to the kernel's before
    // freeing them.
    let kernel_space = kernel_process().address_space();
    let (_, flags) = Cr3::read();
    unsafe {
        Cr3::write(kernel_space.cr3_frame(), flags);
    }
    let freed = unsafe { space.free() };
    crate::trace_info!(
        "[PROCESS] Freed {} frames of process {}",
        freed,
        process_id.raw()
    );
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
#[allow(dead_code)] // not called yet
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
#[allow(dead_code)] // not called yet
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

/// Exit codes of the last processes that finished, for `wait`. A short list is enough: the
/// shell waits for the one program it started.
static EXIT_CODES: IrqMutex<[(u16, i32); 8]> = IrqMutex::new([(0, 0); 8]);

fn remember_exit(id: ProcessId, code: i32) {
    let mut codes = EXIT_CODES.lock();
    codes.rotate_right(1);
    codes[0] = (id.raw(), code);
}

/// True while the process is still in the process table.
pub fn is_running(id: ProcessId) -> bool {
    lookup(id).is_some()
}

/// Block the calling kernel thread until the process has exited, and return its exit code.
/// Other threads keep running while we wait; when none of them can run, the idle task halts
/// the CPU, so there is no `hlt` here (it would hold the prompt back until the next tick).
pub fn wait(id: ProcessId) -> Option<i32> {
    while is_running(id) {
        scheduler::yield_now();
    }
    EXIT_CODES
        .lock()
        .iter()
        .find(|(pid, _)| *pid == id.raw())
        .map(|(_, code)| *code)
}
