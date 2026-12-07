.global isr0
.global isr1
.global syscall_int80_stub
.extern syscall_int80_handler
.global syscall_entry_stub
.extern syscall_linux_handler
.extern syscall_kernel_rsp
.extern syscall_user_rsp

isr0:
    iretq

isr1:
    iretq

syscall_int80_stub:
    pushq %rax
    pushq %rbx
    pushq %rcx
    pushq %rdx
    pushq %rsi
    pushq %rdi
    pushq %r8
    pushq %r9
    pushq %r10
    pushq %r11

    movq %rsp, %rdi
    call syscall_int80_handler
    movq %rax, 72(%rsp)

    popq %r11
    popq %r10
    popq %r9
    popq %r8
    popq %rdi
    popq %rsi
    popq %rdx
    popq %rcx
    popq %rbx
    popq %rax
    iretq

# Entry for the `syscall` instruction (see arch/x86_64/syscall_entry.rs). The CPU arrives here
# in ring 0 with interrupts off, but still on the user stack, with the user return address in
# rcx and the user flags in r11.
syscall_entry_stub:
    movq %rsp, syscall_user_rsp(%rip)
    movq syscall_kernel_rsp(%rip), %rsp

    # The frame iretq needs to go back: SS, RSP, RFLAGS, CS, RIP.
    pushq $0x23                     # user data selector
    pushq syscall_user_rsp(%rip)
    pushq %r11                      # user flags
    pushq $0x1B                     # user code selector
    pushq %rcx                      # user return address

    # The call number and the argument registers (struct SyscallFrame). 12 words in all, so
    # the stack stays 16-byte aligned for the call.
    pushq %rax
    pushq %rdi
    pushq %rsi
    pushq %rdx
    pushq %r10
    pushq %r8
    pushq %r9

    movq %rsp, %rdi
    call syscall_linux_handler      # result in rax

    popq %r9
    popq %r8
    popq %r10
    popq %rdx
    popq %rsi
    popq %rdi
    addq $8, %rsp                   # the saved call number; rax keeps the result
    iretq
