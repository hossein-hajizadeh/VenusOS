/* Files and the keyboard from C, with nothing but the standard library: fgets from stdin,
 * fopen/fprintf/fgets on a file, stat, and an error message from errno. */
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

#define FILE_NAME "/c_test.txt"

int main(void)
{
    char name[64];
    printf("What is your name? ");
    fflush(stdout);
    if (!fgets(name, sizeof name, stdin))
        return 1;
    name[strcspn(name, "\n")] = 0;
    printf("Hello, %s!\n", name);

    /* Write a file, then add a line at its end. */
    FILE *f = fopen(FILE_NAME, "w");
    if (!f) {
        printf("cannot create %s: %s\n", FILE_NAME, strerror(errno));
        return 1;
    }
    fprintf(f, "This file was written by a C program.\n");
    fprintf(f, "%s was here.\n", name);
    fclose(f);

    f = fopen(FILE_NAME, "a");
    fprintf(f, "Squares: %d %d %d\n", 1 * 1, 2 * 2, 3 * 3);
    fclose(f);

    struct stat st;
    if (stat(FILE_NAME, &st) == 0)
        printf("%s is %ld bytes. It says:\n", FILE_NAME, (long)st.st_size);

    /* Read it back, line by line. */
    f = fopen(FILE_NAME, "r");
    char line[128];
    int n = 0;
    while (fgets(line, sizeof line, f))
        printf("  %d: %s", ++n, line);
    fclose(f);

    /* The CD can be read but not written. */
    f = fopen("/media/cdrom/README.TXT", "r");
    if (f && fgets(line, sizeof line, f))
        printf("first line of /media/cdrom/README.TXT: %s", line);
    if (f)
        fclose(f);
    if (!fopen("/media/cdrom/new.txt", "w"))
        printf("writing to the CD: %s\n", strerror(errno));
    return 0;
}
