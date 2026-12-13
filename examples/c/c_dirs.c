/* Folders, the current folder and redirecting output, with the plain C and POSIX calls:
 * uname, mkdir, chdir, getcwd, access, opendir/readdir, dup/dup2, rmdir. */
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <unistd.h>

static void list(const char *path)
{
    DIR *dir = opendir(path);
    if (!dir) {
        perror(path);
        return;
    }
    printf("  in %s:", path);
    struct dirent *entry;
    while ((entry = readdir(dir)) != NULL) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0)
            continue;
        printf(" %s%s", entry->d_name, entry->d_type == DT_DIR ? "/" : "");
    }
    printf("\n");
    closedir(dir);
}

static void show_cwd(void)
{
    char cwd[128];
    if (getcwd(cwd, sizeof cwd))
        printf("  current folder: %s\n", cwd);
}

int main(void)
{
    struct utsname name;
    uname(&name);
    printf("Running on %s %s (%s)\n", name.sysname, name.release, name.machine);

    printf("mkdir /demo, then chdir into it\n");
    if (mkdir("/demo", 0755) != 0)
        perror("mkdir /demo");
    show_cwd();
    chdir("demo");
    show_cwd();

    /* A relative name: the file lands in /demo. */
    FILE *f = fopen("hello.txt", "w");
    fprintf(f, "hello from c_dirs\n");
    fclose(f);
    printf("  hello.txt %s\n", access("hello.txt", F_OK) == 0 ? "exists" : "is missing");
    printf("  nothing.txt %s\n", access("nothing.txt", F_OK) == 0 ? "exists" : "is missing");
    list(".");

    /* Send standard output into a file for a moment: keep a copy of the screen (fd 1), point
     * fd 1 at the file, print, then point it back. */
    printf("dup2: printing into out.txt\n");
    fflush(stdout);
    int screen = dup(1);
    int file = open("out.txt", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    dup2(file, 1);
    close(file);
    printf("this line went into the file\n");
    fflush(stdout);
    dup2(screen, 1);
    close(screen);

    char line[64] = {0};
    f = fopen("out.txt", "r");
    fgets(line, sizeof line, f);
    fclose(f);
    printf("  out.txt says: %s", line);

    printf("cleaning up\n");
    unlink("hello.txt");
    unlink("out.txt");
    chdir("..");
    show_cwd();
    if (rmdir("/demo") != 0)
        perror("rmdir /demo");
    list("/");
    return 0;
}
