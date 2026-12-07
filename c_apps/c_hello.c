/* The first C program for VenusOS. It is built with musl libc (see the Makefile), so printf
 * ends up in the Linux `write` system call, which the kernel answers through the `syscall`
 * instruction. */
#include <stdio.h>

int main(void)
{
    printf("Hello from C on VenusOS!\n");
    return 0;
}
