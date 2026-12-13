/* Pipes, select and poll, and starting a program with its input and output redirected.
 *
 *   tcc /media/cdrom/examples/pipes.c -o /tmp/pipes
 *   /tmp/pipes
 *
 * The program starts a copy of itself (`pipes upper`) that turns the lines it reads into
 * capitals: once through two pipes, once through two files.
 */
#include <ctype.h>
#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <stdio.h>
#include <string.h>
#include <sys/select.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

/* Milliseconds since some moment, to time the waits. */
static long now_ms(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* Is a read on fd possible now, or within `ms` milliseconds? */
static int readable(int fd, int ms)
{
    fd_set set;
    FD_ZERO(&set);
    FD_SET(fd, &set);
    struct timeval timeout = {ms / 1000, (ms % 1000) * 1000};
    return select(fd + 1, &set, NULL, NULL, &timeout);
}

/* The child: copy its input to its output in capitals. */
static int upper(void)
{
    char line[128];
    while (fgets(line, sizeof line, stdin)) {
        for (char *c = line; *c; c++)
            *c = toupper((unsigned char)*c);
        fputs(line, stdout);
    }
    return 0;
}

/* Start `path upper` with the file actions in `fa`. */
static void run_upper(const char *path, posix_spawn_file_actions_t *fa, pid_t *pid)
{
    char *argv[] = {(char *)path, "upper", NULL};
    int err = posix_spawn(pid, path, fa, NULL, argv, environ);
    if (err)
        printf("posix_spawn: %s\n", strerror(err));
}

/* Wait for the child and say how it ended. */
static void ended(pid_t pid)
{
    int status;
    if (waitpid(pid, &status, 0) == pid && WIFEXITED(status))
        printf("child %d exited with %d\n", pid, WEXITSTATUS(status));
}

int main(int argc, char **argv)
{
    if (argc > 1 && strcmp(argv[1], "upper") == 0)
        return upper();

    /* 1. A pipe to ourselves; select waits on it. */
    int p[2];
    if (pipe(p) != 0) {
        perror("pipe");
        return 1;
    }
    printf("pipe: read end %d, write end %d\n", p[0], p[1]);
    long start = now_ms();
    int ready = readable(p[0], 200);
    printf("select on an empty pipe: %d after about %ld ms\n", ready, (now_ms() - start) / 100 * 100);
    write(p[1], "ping", 4);
    printf("select after a write: %d\n", readable(p[0], 200));
    char buf[16] = {0};
    read(p[0], buf, sizeof buf - 1);
    printf("read back: %s\n", buf);

    /* 2. poll: the other end closed. */
    close(p[1]);
    struct pollfd watch = {p[0], POLLIN, 0};
    poll(&watch, 1, 0);
    printf("poll, no writer left: %s\n", watch.revents & POLLHUP ? "POLLHUP" : "?");
    close(p[0]);
    pipe(p);
    close(p[0]);
    watch = (struct pollfd){p[1], POLLOUT, 0};
    poll(&watch, 1, 0);
    printf("poll, no reader left: %s\n", watch.revents & POLLERR ? "POLLERR" : "?");
    close(p[1]);

    /* 3. select with no fds: a short sleep. */
    start = now_ms();
    struct timeval nap = {0, 300000};
    select(0, NULL, NULL, NULL, &nap);
    printf("slept about %ld ms\n", (now_ms() - start) / 100 * 100);

    /* 4. A child that reads from one pipe and writes to another. */
    int in[2], out[2];
    pipe(in);
    pipe(out);
    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_adddup2(&fa, in[0], 0);
    posix_spawn_file_actions_adddup2(&fa, out[1], 1);
    posix_spawn_file_actions_addclose(&fa, in[1]);
    posix_spawn_file_actions_addclose(&fa, out[0]);
    pid_t pid;
    run_upper(argv[0], &fa, &pid);
    posix_spawn_file_actions_destroy(&fa);
    close(in[0]);
    close(out[1]);
    const char *text = "venus\nthrough a pipe\n";
    write(in[1], text, strlen(text));
    close(in[1]);
    char reply[128];
    int got = 0, n;
    while (readable(out[0], 5000) > 0 && (n = read(out[0], reply + got, sizeof reply - 1 - got)) > 0)
        got += n;
    reply[got] = 0;
    close(out[0]);
    printf("from the child:\n%s", reply);
    ended(pid);

    /* 5. The same through files: open actions. */
    FILE *f = fopen("/tmp/pipes_in.txt", "w");
    fputs("and through files\n", f);
    fclose(f);
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_addopen(&fa, 0, "/tmp/pipes_in.txt", O_RDONLY, 0);
    posix_spawn_file_actions_addopen(&fa, 1, "/tmp/pipes_out.txt", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    run_upper(argv[0], &fa, &pid);
    posix_spawn_file_actions_destroy(&fa);
    ended(pid);
    f = fopen("/tmp/pipes_out.txt", "r");
    if (f && fgets(reply, sizeof reply, f))
        printf("in the file: %s", reply);
    if (f)
        fclose(f);
    return 0;
}
