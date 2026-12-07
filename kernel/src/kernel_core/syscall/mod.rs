mod console;
mod fs;
mod helpers;
mod process;
mod types;

pub use types::{SyscallArgs, SyscallError, SyscallNumber, SyscallReturn};

pub fn handle(args: &SyscallArgs) -> SyscallReturn {
    let Some(number) = SyscallNumber::from_raw(args.number) else {
        return SyscallReturn::Error(SyscallError::InvalidNumber);
    };

    match number {
        SyscallNumber::ConsoleWrite => console::write(args, false),
        SyscallNumber::ConsoleWriteLine => console::write(args, true),
        SyscallNumber::ConsoleClear => console::clear(),
        SyscallNumber::ConsoleReadLine => console::read_line(args),
        SyscallNumber::FsWrite => fs::write(args),
        SyscallNumber::FsRead => fs::read(args),
        SyscallNumber::FsDelete => fs::delete(args),
        SyscallNumber::FsList => fs::list(args),
        SyscallNumber::ProcessExit => process::exit(args),
        SyscallNumber::ProcessGetPid => process::get_pid(args),
    }
}

/// C-compatible syscall handler for assembly stubs
#[no_mangle]
pub extern "C" fn syscall_handler_c() {
    // Get syscall number from RAX
    let syscall_num: u64;
    unsafe {
        core::arch::asm!("mov {}, rax", out(reg) syscall_num);
    }

    // Create syscall args
    let args = SyscallArgs {
        number: syscall_num,
        arg0: 0,
        arg1: 0,
        arg2: 0,
        arg3: 0,
        arg4: 0,
        arg5: 0,
    };

    // Handle the syscall
    let result = handle(&args);

    // Store result back in RAX
    unsafe {
        match result {
            SyscallReturn::Value(value) => {
                core::arch::asm!("mov rax, {}", in(reg) value);
            }
            SyscallReturn::Error(err) => {
                core::arch::asm!("mov rax, {}", in(reg) err.to_raw());
            }
        }
    }
}
