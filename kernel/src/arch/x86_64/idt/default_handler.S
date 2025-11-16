.global default_handler

default_handler:
    cli           # interrupts off
1:
    hlt           # freeze CPU safely
    jmp 1b
