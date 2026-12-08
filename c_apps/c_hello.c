/* The first C program for VenusOS. It is built with musl libc (see the Makefile), so printf
 * ends up in the Linux `writev` system call, which the kernel answers through the `syscall`
 * instruction. argc and argv come from the stack the kernel prepares, as on Linux. */
#include <stdio.h>

int main(int argc, char **argv)
{
    printf("Hello from C on VenusOS!\n");
    printf("my name is %s, and 6 * 7 = %d\n", argc > 0 ? argv[0] : "?", 6 * 7);
    for (int i = 1; i < argc; i++)
        printf("argument %d: %s\n", i, argv[i]);
    return 0;
}
