use core::arch::asm;

#[allow(clippy::too_many_arguments)]
pub(super) fn invoke(
    number: u64,
    arg0: u64,
    arg1: u64,
    arg2: u64,
    arg3: u64,
    arg4: u64,
    arg5: u64,
) -> i64 {
    let mut result: i64;
    unsafe {
        asm!(
            "push rbx",
            "mov rbx, {arg0}",
            "int 0x80",
            "pop rbx",
            arg0 = in(reg) arg0,
            inlateout("rax") number as i64 => result,
            inlateout("rcx") arg1 => _,
            inlateout("rdx") arg2 => _,
            inlateout("rsi") arg3 => _,
            inlateout("rdi") arg4 => _,
            inlateout("r8") arg5 => _,
            options(preserves_flags)
        );
    }
    result
}
