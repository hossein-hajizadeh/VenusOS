# Entering user mode for the first time. (Ways back into the kernel are in
# interrupts/isr_stub.S: int 0x80 and the syscall instruction.)
.section .text


.global user_entry_stub
user_entry_stub:
    # Entry point for switching to user mode
    # Arguments: rdi = stack_top, rsi = entry_point
    
    cli

    mov %rdi, %rax        # user stack pointer
    mov %rsi, %rbx        # user entry point

    mov $0x23, %rcx       # user data selector (RPL=3)
    push %rcx             # SS
    push %rax             # RSP

    pushf
    pop %rax
    or $0x200, %rax       # ensure IF set
    push %rax             # RFLAGS

    mov $0x1B, %rcx       # user code selector (RPL=3)
    push %rcx             # CS
    push %rbx             # RIP

    mov $0x23, %ax
    mov %ax, %ds
    mov %ax, %es
    mov %ax, %fs
    mov %ax, %gs

    # The program starts with every register 0, as on Linux. Kernel values must not leak into
    # it, and the ABI gives rdx a meaning at entry: a function for atexit, or 0. glibc registers
    # it, so a leftover value there was called when the program exited.
    xor %eax, %eax
    xor %ebx, %ebx
    xor %ecx, %ecx
    xor %edx, %edx
    xor %esi, %esi
    xor %edi, %edi
    xor %ebp, %ebp
    xor %r8d, %r8d
    xor %r9d, %r9d
    xor %r10d, %r10d
    xor %r11d, %r11d
    xor %r12d, %r12d
    xor %r13d, %r13d
    xor %r14d, %r14d
    xor %r15d, %r15d

    iretq
