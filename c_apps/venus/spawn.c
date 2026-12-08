/* posix_spawn and posix_spawnp for VenusOS.
 *
 * musl builds posix_spawn from clone, execve and a pipe, which VenusOS does not have. VenusOS
 * has one system call that starts a program instead (number 1000, see
 * kernel_core/syscall/linux/spawn.rs). These two functions, with the standard signatures, sit
 * on it; every C program is linked with this file, so the linker takes them instead of musl's,
 * and tcc's copy of musl's libc.a has them in place of musl's (see the Makefile). waitpid and
 * wait need nothing: they are the Linux wait4 call, which the kernel answers.
 *
 * The file actions work: dup2, close and open, and chdir and fchdir (musl's _np ones). The
 * system call passes on only fd 0, 1 and 2, so the actions are worked through here, on a table
 * of which of the caller's fds each of the new program's fds would be; what fd 0, 1 and 2 end up
 * as goes to the kernel. An open action opens the file here and closes it again once the program
 * has it; chdir changes the caller's folder for the moment of the start.
 *
 * The attributes (signals, process groups) are ignored: VenusOS has neither. */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

#define SYS_venus_spawn 1000

/* musl keeps the file actions as a list of these (its src/process/fdop.h), filled by
 * posix_spawn_file_actions_add*; the newest is first. */
struct fdop {
    struct fdop *next, *prev;
    int cmd, fd, srcfd, oflag;
    mode_t mode;
    char path[];
};
#define FDOP_CLOSE 1
#define FDOP_DUP2 2
#define FDOP_OPEN 3
#define FDOP_CHDIR 4
#define FDOP_FCHDIR 5

/* The fds the file actions may name: more than a process here can have open. */
#define MAX_FDS 64

/* The file actions worked through so far. */
struct plan {
    int fds[MAX_FDS];     /* the caller's fd each of the new program's fds is, -1 if closed */
    int opened[MAX_FDS];  /* fds opened for open actions, closed after the start */
    int opened_count;
    char cwd[PATH_MAX];   /* the caller's folder, if an action changed it */
    int moved;
};

/* Remember the caller's folder before the first chdir action. */
static int remember_cwd(struct plan *plan)
{
    if (plan->moved)
        return 0;
    if (!getcwd(plan->cwd, sizeof plan->cwd))
        return errno;
    plan->moved = 1;
    return 0;
}

/* Do one file action on the plan; returns 0 or an errno. */
static int apply(struct plan *plan, const struct fdop *op)
{
    if (op->cmd != FDOP_CHDIR && (op->fd < 0 || op->fd >= MAX_FDS))
        return EBADF;
    switch (op->cmd) {
    case FDOP_CLOSE:
        plan->fds[op->fd] = -1;
        return 0;
    case FDOP_DUP2:
        if (op->srcfd < 0 || op->srcfd >= MAX_FDS || plan->fds[op->srcfd] < 0)
            return EBADF;
        plan->fds[op->fd] = plan->fds[op->srcfd];
        return 0;
    case FDOP_OPEN: {
        if (plan->opened_count == MAX_FDS)
            return EMFILE;
        int fd = open(op->path, op->oflag, op->mode);
        if (fd < 0)
            return errno;
        plan->opened[plan->opened_count++] = fd;
        plan->fds[op->fd] = fd;
        return 0;
    }
    case FDOP_CHDIR: {
        int err = remember_cwd(plan);
        if (err)
            return err;
        return chdir(op->path) ? errno : 0;
    }
    case FDOP_FCHDIR: {
        int err = remember_cwd(plan);
        if (err)
            return err;
        if (plan->fds[op->fd] < 0)
            return EBADF;
        return fchdir(plan->fds[op->fd]) ? errno : 0;
    }
    default:
        return EINVAL;
    }
}

int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *actions,
                const posix_spawnattr_t *attr, char *const argv[], char *const envp[])
{
    (void)attr;
    struct plan plan = {.opened_count = 0, .moved = 0};
    /* The new program would start with what the caller has open. */
    for (int fd = 0; fd < MAX_FDS; fd++)
        plan.fds[fd] = fcntl(fd, F_GETFD) < 0 ? -1 : fd;

    int err = 0;
    if (actions && actions->__actions) {
        const struct fdop *op = actions->__actions;
        while (op->next)
            op = op->next;
        for (; op && !err; op = op->prev)
            err = apply(&plan, op);
    }
    if (!err) {
        int stdio[3] = {plan.fds[0], plan.fds[1], plan.fds[2]};
        long result = syscall(SYS_venus_spawn, path, argv, envp, stdio);
        if (result < 0)
            err = errno;
        else if (pid)
            *pid = (pid_t)result;
    }

    for (int i = 0; i < plan.opened_count; i++)
        close(plan.opened[i]);
    if (plan.moved)
        chdir(plan.cwd);
    return err;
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
