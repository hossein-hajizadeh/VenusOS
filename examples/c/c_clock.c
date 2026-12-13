/* The date from the real-time clock, and sleeping: time, gmtime, strftime, sleep, usleep and
 * clock_gettime. */
#include <stdio.h>
#include <time.h>
#include <unistd.h>

static double seconds_since(const struct timespec *start)
{
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (now.tv_sec - start->tv_sec) + (now.tv_nsec - start->tv_nsec) / 1e9;
}

int main(void)
{
    time_t now = time(NULL);
    char text[64];
    strftime(text, sizeof text, "%A %d %B %Y, %H:%M:%S UTC", gmtime(&now));
    printf("It is %s\n", text);

    struct timespec start;
    clock_gettime(CLOCK_MONOTONIC, &start);
    for (int i = 3; i > 0; i--) {
        printf("%d...\n", i);
        sleep(1);
    }
    printf("slept 3 x 1 s: %.2f s passed\n", seconds_since(&start));

    clock_gettime(CLOCK_MONOTONIC, &start);
    for (int i = 0; i < 4; i++)
        usleep(250000);
    printf("slept 4 x 0.25 s: %.2f s passed\n", seconds_since(&start));
    return 0;
}
