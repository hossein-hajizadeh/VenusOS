.global isr0
.global isr1
.global syscall_int80_stub
.extern syscall_int80_handler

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
