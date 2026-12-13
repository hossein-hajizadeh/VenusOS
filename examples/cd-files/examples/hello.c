/* A C program to compile on VenusOS itself, with tcc:
 *
 *   tcc /media/cdrom/examples/hello.c -o /tmp/hello     compile
 *   /tmp/hello Venus                                    run
 *
 * Copy it to the disk to change it: fs copy /media/cdrom/examples/hello.c /hello.c, then
 * kibi /hello.c.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct point {
    int x, y;
};

static int is_prime(int n)
{
    for (int d = 2; d * d <= n; d++)
        if (n % d == 0)
            return 0;
    return n > 1;
}

int main(int argc, char **argv)
{
    const char *name = argc > 1 ? argv[1] : "world";
    printf("Hello, %s! This program was compiled on VenusOS.\n", name);

    printf("primes:");
    for (int n = 2; n < 50; n++)
        if (is_prime(n))
            printf(" %d", n);
    printf("\n");

    struct point *p = malloc(sizeof *p);
    p->x = 3;
    p->y = 4;
    printf("point (%d, %d), squared length %d\n", p->x, p->y, p->x * p->x + p->y * p->y);
    free(p);

    char text[64];
    snprintf(text, sizeof text, "%s has %zu letters", name, strlen(name));
    puts(text);
    return 0;
}
