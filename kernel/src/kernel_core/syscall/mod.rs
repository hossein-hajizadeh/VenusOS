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
        SyscallNumber::FsWrite => fs::write(args),
        SyscallNumber::FsRead => fs::read(args),
        SyscallNumber::FsDelete => fs::delete(args),
        SyscallNumber::ProcessExit => process::exit(args),
        SyscallNumber::ProcessGetPid => process::get_pid(args),
    }
}
