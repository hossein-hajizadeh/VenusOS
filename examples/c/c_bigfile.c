/* Reading and writing parts of a file: many small writes, lseek into the middle, O_APPEND, a
 * gap after the end, ftruncate, and a file that has to move on the disk because another file
 * sits right after it. Each check prints ok or FAILED. */
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define CHUNK 1024
#define CHUNKS 200

static int failures;

static void check(int good, const char *what)
{
    printf("  %-44s %s\n", what, good ? "ok" : "FAILED");
    if (!good)
        failures++;
}

/* The byte at position i of the test pattern. */
static char pattern(long i)
{
    return 'a' + (i * 7 + i / 1000) % 26;
}

static long size_of(const char *path)
{
    struct stat st;
    return stat(path, &st) == 0 ? (long)st.st_size : -1;
}

int main(void)
{
    char buf[CHUNK];
    struct timespec start, end;

    printf("Writing %d KiB in %d writes of 1 KiB\n", CHUNKS, CHUNKS);
    int fd = open("/big.bin", O_RDWR | O_CREAT | O_TRUNC, 0644);
    clock_gettime(CLOCK_MONOTONIC, &start);
    for (long c = 0; c < CHUNKS; c++) {
        for (int i = 0; i < CHUNK; i++)
            buf[i] = pattern(c * CHUNK + i);
        write(fd, buf, CHUNK);
    }
    clock_gettime(CLOCK_MONOTONIC, &end);
    double ms = (end.tv_sec - start.tv_sec) * 1e3 + (end.tv_nsec - start.tv_nsec) / 1e6;
    printf("  took %.0f ms\n", ms);
    check(size_of("/big.bin") == CHUNKS * CHUNK, "size is 200 KiB");

    int same = 1;
    lseek(fd, 0, SEEK_SET);
    for (long c = 0; c < CHUNKS && same; c++) {
        if (read(fd, buf, CHUNK) != CHUNK)
            same = 0;
        for (int i = 0; i < CHUNK && same; i++)
            same = buf[i] == pattern(c * CHUNK + i);
    }
    check(same, "read back, every byte the same");

    lseek(fd, 100000, SEEK_SET);
    write(fd, "MIDDLE", 6);
    lseek(fd, 99998, SEEK_SET);
    read(fd, buf, 10);
    check(memcmp(buf + 2, "MIDDLE", 6) == 0 && buf[0] == pattern(99998) && buf[9] == pattern(100007),
          "write in the middle keeps its neighbours");
    close(fd);

    fd = open("/big.bin", O_WRONLY | O_APPEND);
    write(fd, "END", 3);
    close(fd);
    check(size_of("/big.bin") == CHUNKS * CHUNK + 3, "O_APPEND adds at the end");

    fd = open("/big.bin", O_RDWR);
    ftruncate(fd, 1000);
    check(size_of("/big.bin") == 1000, "ftruncate to 1000 bytes");
    lseek(fd, 5000, SEEK_SET);
    write(fd, "X", 1);
    lseek(fd, 1000, SEEK_SET);
    int zeros = read(fd, buf, CHUNK) == CHUNK;
    for (int i = 0; i < CHUNK && zeros; i++)
        zeros = buf[i] == 0;
    check(zeros && size_of("/big.bin") == 5001, "a gap after the end reads as zeros");
    close(fd);

    /* a.txt gets a small run, b.txt the sectors right after it; a.txt then grows and has to
     * move. Both must keep their contents. */
    int a = open("/a.txt", O_RDWR | O_CREAT | O_TRUNC, 0644);
    write(a, "first part of a. ", 17);
    int b = open("/b.txt", O_RDWR | O_CREAT | O_TRUNC, 0644);
    write(b, "this is b", 9);
    close(b);
    for (int i = 0; i < 100; i++)
        write(a, "more of a, ", 11);
    close(a);
    a = open("/a.txt", O_RDONLY);
    read(a, buf, 17);
    int a_ok = memcmp(buf, "first part of a. ", 17) == 0 && size_of("/a.txt") == 17 + 1100;
    lseek(a, -11, SEEK_END);
    read(a, buf, 11);
    a_ok = a_ok && memcmp(buf, "more of a, ", 11) == 0;
    close(a);
    b = open("/b.txt", O_RDONLY);
    int n = read(b, buf, sizeof buf);
    close(b);
    check(a_ok, "a file that grows past its neighbour moves");
    check(n == 9 && memcmp(buf, "this is b", 9) == 0, "and the neighbour is untouched");

    unlink("/big.bin");
    unlink("/a.txt");
    unlink("/b.txt");
    printf(failures ? "%d checks FAILED\n" : "all checks passed\n", failures);
    return failures != 0;
}
