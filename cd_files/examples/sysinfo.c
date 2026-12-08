/* What a C program can learn about the system it runs on.
 *
 *   tcc /media/cdrom/examples/sysinfo.c -o /tmp/sysinfo
 *   /tmp/sysinfo
 */
#include <stdio.h>
#include <sys/stat.h>
#include <sys/statfs.h>
#include <sys/sysinfo.h>
#include <sys/times.h>
#include <sys/utsname.h>
#include <unistd.h>

static void disk(const char *path)
{
    struct statfs fs;
    if (statfs(path, &fs) != 0) {
        printf("%-14s ?\n", path);
        return;
    }
    unsigned long long size = (unsigned long long)fs.f_blocks * fs.f_bsize / 1024;
    unsigned long long free = (unsigned long long)fs.f_bfree * fs.f_bsize / 1024;
    printf("%-14s %10llu KiB, %10llu KiB free%s\n", path, size, free,
           fs.f_flags & 1 ? " (read-only)" : "");
}

int main(void)
{
    struct utsname name;
    uname(&name);
    printf("system:  %s %s\n", name.sysname, name.release);
    printf("process: %d, started by %d\n", getpid(), getppid());
    printf("CPUs:    %ld\n", sysconf(_SC_NPROCESSORS_ONLN));

    struct sysinfo info;
    if (sysinfo(&info) == 0) {
        printf("uptime:  %ld s\n", info.uptime);
        printf("memory:  %lu KiB, %lu KiB free\n", info.totalram * info.mem_unit / 1024,
               info.freeram * info.mem_unit / 1024);
    }

    disk("/");
    disk("/tmp");
    disk("/media/cdrom");

    FILE *f = fopen("/tmp/sysinfo.txt", "w");
    fputs("hi\n", f);
    fclose(f);
    printf("chmod:   %s\n", chmod("/tmp/sysinfo.txt", 0600) == 0 ? "ok" : "failed");

    struct tms t;
    printf("ticks:   %ld since boot\n", (long)times(&t));
    return 0;
}
