.section .text.boot, "ax"
.code32
.globl _start
.extern kmain

.set MSR_EFER, 0xC0000080

_start:
    cli

    movl %eax, saved_multiboot_magic
    movl %ebx, saved_multiboot_info

    movl $stack_top, %esp

    # Set CR4.PAE
    movl %cr4, %eax
    orl $0x20, %eax
    movl %eax, %cr4

    # Load PML4 into CR3
    movl $p4_table, %eax
    movl %eax, %cr3

    # Enable Long Mode + NX bit via EFER
    movl $MSR_EFER, %ecx
    rdmsr
    orl $0x00000900, %eax
    wrmsr

    # Enable paging (CR0.PG) and ensure protection (CR0.PE)
    movl %cr0, %eax
    orl $0x80000001, %eax
    movl %eax, %cr0

    # Load 64-bit GDT
    lgdt gdt64_descriptor

    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs

    # Jump to 64-bit mode
    ljmp $0x08, $long_mode_entry

.code64
long_mode_entry:
    movabsq $stack_top, %rsp

    movl $0x10, %eax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs

    movl saved_multiboot_magic(%rip), %edi
    movl saved_multiboot_info(%rip), %esi

    call kmain

.Lhang:
    hlt
    jmp .Lhang

.section .data
.align 4096
p4_table:
    .quad p3_table + 0x03
    .fill 511, 8, 0

.align 4096
p3_table:
    .set gi, 0
    .rept 5
        .quad (gi << 30) | 0x83
        .set gi, gi + 1
    .endr
    .fill 507, 8, 0

.align 16
gdt64:
    .quad 0x0000000000000000
    .quad 0x00209a0000000000
    .quad 0x0000920000000000
gdt64_descriptor:
    .word gdt64_end - gdt64 - 1
    .quad gdt64
gdt64_end:

.section .bss
.align 16
saved_multiboot_magic:
    .long 0
saved_multiboot_info:
    .quad 0

.align 16
stack_bottom:
    .skip 4096 * 4
stack_top:
