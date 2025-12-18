use super::raw;

const SYSCALL_PROCESS_EXIT: u64 = 20;

pub fn exit(exit_code: i32) -> ! {
    let _ = raw::invoke(SYSCALL_PROCESS_EXIT, exit_code as u64, 0, 0, 0, 0, 0);
    wait_forever()
}

fn wait_forever() -> ! {
    loop {
        core::hint::spin_loop();
    }
}
