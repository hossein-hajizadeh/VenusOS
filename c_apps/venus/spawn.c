/* posix_spawn and posix_spawnp for VenusOS.
 *
 * musl builds posix_spawn from clone, execve and a pipe, which VenusOS does not have. VenusOS
 * has one system call that starts a program instead (number 1000, see
 * kernel_core/syscall/linux/spawn.rs). These two functions, with the standard signatures, sit
 * on it; every C program is linked with this file, so the linker takes them instead of musl's.
 * waitpid and wait need nothing: they are the Linux wait4 call, which the kernel answers.
 *
 * Not supported: the file actions (the child always gets the terminal as fd 0, 1 and 2) and
 * the attributes (signals, process groups); they are ignored. */
#include <errno.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

#define SYS_venus_spawn 1000

int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *actions,
                const posix_spawnattr_t *attr, char *const argv[], char *const envp[])
{
    (void)actions;
    (void)attr;
    long result = syscall(SYS_venus_spawn, path, argv, envp);
    if (result < 0)
        return errno;
    if (pid)
        *pid = (pid_t)result;
    return 0;
}

/* The same, but a name without '/' is looked for in the folders of PATH, as name and then as
 * name.elf (the programs on the CDs end in .elf). */
int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *actions,
                 const posix_spawnattr_t *attr, char *const argv[], char *const envp[])
{
    if (strchr(file, '/'))
        return posix_spawn(pid, file, actions, attr, argv, envp);
    const char *dirs = getenv("PATH");
    if (!dirs)
        dirs = "/apps";
    static const char *const suffixes[] = {"", ".elf"};
    char path[512];
    while (*dirs) {
        size_t len = strcspn(dirs, ":");
        for (int i = 0; i < 2; i++) {
            snprintf(path, sizeof path, "%.*s/%s%s", (int)len, dirs, file, suffixes[i]);
            if (access(path, F_OK) == 0)
                return posix_spawn(pid, path, actions, attr, argv, envp);
        }
        dirs += len;
        if (*dirs == ':')
            dirs++;
    }
    return ENOENT;
}
