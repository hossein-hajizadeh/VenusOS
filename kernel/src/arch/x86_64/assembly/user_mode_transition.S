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

    iretq
