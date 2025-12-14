# Assembly stubs for user mode entry and return
.section .text

.global user_entry_stub
user_entry_stub:
    # Entry point for switching to user mode
    # Arguments: rdi = stack_top, rsi = entry_point
    
    # Save current kernel context
    push %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    
    # Setup stack for IRETQ
    # Stack will be: SS, RSP, RFLAGS, CS, RIP
    
    # Disable interrupts
    cli
    
    # Setup user stack pointer
    mov %rdi, %rsp
    
    # Push user stack segment (ring 3 data segment)
    mov $0x20, %rax       # User data selector (ring 3)
    push %rax
    
    # Push user stack pointer (already in rsp)
    push %rsp
    
    # Push RFLAGS with IF bit set
    pushf
    pop %rax
    or $0x200, %rax       # Set interrupt flag
    push %rax
    
    # Push user code segment (ring 3 code segment)
    mov $0x18, %rax       # User code selector (ring 3)
    push %rax
    
    # Push user entry point
    push %rsi
    
    # Enable interrupts and return to user mode
    sti
    iretq                 # Return to user mode

.global user_return_stub
user_return_stub:
    # Called when user mode returns to kernel (via syscall)
    # Save user context
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    
    # Call C syscall handler
    call syscall_handler_c
    
    # Restore user context
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    
    # Return to user mode
    iretq

# Simple user program that just exits
.global user_program_start
user_program_start:
    # User program entry point
    # For now, just do a syscall to exit with code 0
    mov $0, %rax          # syscall number 0 = exit
    mov $0, %rdi          # exit code 0
    syscall               # Make syscall to exit
    
    # If syscall doesn't work, loop forever
user_loop:
    hlt
    jmp user_loop

# Syscall entry stub
.global syscall_entry_stub
syscall_entry_stub:
    # Entry point for syscalls from user mode
    # Switch to kernel stack and call handler
    push %rdi
    push %rsi
    push %rdx
    push %rcx
    push %r8
    push %r9
    push %r10
    push %r11
    
    # Call C syscall handler
    call syscall_handler_c
    
    # Restore registers
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rcx
    pop %rdx
    pop %rsi
    pop %rdi
    
    # Return to user mode
    iretq
