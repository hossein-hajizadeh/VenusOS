/* Asks for a name and adds it to the end of /names.txt (on the disk; run `fs format` once on
 * a new disk). `fs cat names.txt` in the shell shows everyone so far. */
#include <stdio.h>
#include <string.h>

int main(void)
{
    char name[64];

    printf("What is your name? ");
    fflush(stdout);                     /* show the question before waiting for the keyboard */

    if (fgets(name, sizeof name, stdin) == NULL)
        return 1;
    name[strcspn(name, "\n")] = '\0';   /* drop the Enter at the end */

    FILE *f = fopen("/names.txt", "a"); /* "a" = append; the file is created if it does not exist */
    if (f == NULL) {
        perror("cannot open /names.txt");
        return 1;
    }
    fprintf(f, "%s\n", name);
    fclose(f);

    printf("Saved %s to /names.txt\n", name);
    return 0;
}
