    .section .multiboot2_header
    .align 8
    .global multiboot2_header

multiboot2_header:
    # magic number
    .long 0xe85250d6
    # architecture
    .long 0x0
    # header length
    .long (mboot_end - multiboot2_header)
    # checksum
    .long -(0xe85250d6 + 0x0 + (mboot_end - multiboot2_header))

    # framebuffer request tag (type=5)
    .word 5
    .word 0
    .long 20
    .long 0
    .long 0
    .long 0

    .align 8
    # end tag
    .word 0
    .word 0
    .long 8

mboot_end:
