/* A menu that starts other programs, like the DOS shells did: it lists the programs in the
 * folders of PATH, starts the one picked with posix_spawnp and waits for it with waitpid, then
 * shows its exit code and comes back. It also shows the environment it got from the shell. */
#include <dirent.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>

extern char **environ;

#define MAX_PROGRAMS 48

static char names[MAX_PROGRAMS][32];
static int count;

/* Every <name>.elf in the folders of PATH, each name once. */
static void find_programs(void)
{
    char dirs[512];
    snprintf(dirs, sizeof dirs, "%s", getenv("PATH") ? getenv("PATH") : "/apps");
    for (char *dir = strtok(dirs, ":"); dir; dir = strtok(NULL, ":")) {
        DIR *d = opendir(dir);
        if (!d)
            continue;
        struct dirent *e;
        while ((e = readdir(d)) && count < MAX_PROGRAMS) {
            size_t len = strlen(e->d_name);
            if (len < 5 || len - 4 >= sizeof names[0] || strcmp(e->d_name + len - 4, ".elf"))
                continue;
            char name[32];
            snprintf(name, sizeof name, "%.*s", (int)(len - 4), e->d_name);
            int seen = 0;
            for (int i = 0; i < count; i++)
                seen |= !strcmp(names[i], name);
            if (!seen && strcmp(name, "c_menu"))
                strcpy(names[count++], name);
        }
        closedir(d);
    }
}

int main(void)
{
    printf("PATH=%s\nHOME=%s\n", getenv("PATH"), getenv("HOME"));
    find_programs();
    for (;;) {
        printf("\n");
        for (int i = 0; i < count; i++)
            printf("%2d %-12s%s", i + 1, names[i], i % 4 == 3 ? "\n" : "");
        printf("\nWhich program (number or name, q to quit)? ");
        fflush(stdout);
        char line[32];
        if (!fgets(line, sizeof line, stdin) || !strcmp(line, "q\n"))
            return 0;
        line[strcspn(line, "\n")] = 0;
        int pick = atoi(line);
        char *name = pick >= 1 && pick <= count ? names[pick - 1] : line;
        if (!*name)
            continue;

        char *argv[] = {name, "started", "by", "c_menu", NULL};
        pid_t pid;
        int err = posix_spawnp(&pid, name, NULL, NULL, argv, environ);
        if (err) {
            printf("cannot start %s: %s\n", name, strerror(err));
            continue;
        }
        int status;
        waitpid(pid, &status, 0);
        printf("[c_menu] %s (pid %d) ended with code %d\n", name, pid,
               WIFEXITED(status) ? WEXITSTATUS(status) : -1);
    }
}
