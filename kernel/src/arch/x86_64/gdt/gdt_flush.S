
.global gdt_flush

gdt_flush:
    lgdt (%rdi)

    mov $0x10, %ax
    mov %ax, %ds
    mov %ax, %es
    mov %ax, %ss

    mov $0x18, %ax
    ltr %ax

    pushq $0x08
    leaq .next(%rip), %rcx
    pushq %rcx
    lretq

.next:
    retq
