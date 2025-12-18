ENTRY(_start)

SECTIONS {
    . = 1M;

    .text : {
        KEEP(*(.multiboot2_header))
        *(.text*)
    }

    .rodata : {
        *(.rodata*)
    }

    .data : {
        *(.data*)
    }

    .bss : {
        *(.bss*)
        *(COMMON)
        *(.bss.heap*)
    }

    kernel_end = .;
}
