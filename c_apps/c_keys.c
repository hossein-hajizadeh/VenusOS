/* What the keyboard sends, as a Linux program sees it.
 *
 * Part 1, raw mode: every key is shown as the bytes it sends, until q. Ctrl+letter is a control
 * code (Ctrl+A = 1 ... Ctrl+Z = 26), Esc is 27, F1 is "ESC O P", an arrow "ESC [ A", and Alt+x
 * is Esc followed by x.
 * Part 2, normal (canonical) mode: lines are counted until Ctrl+D on an empty line, which a
 * program reads as the end of its input. */
#include <stdio.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>

static void show(const unsigned char *bytes, int n)
{
    printf("  ");
    for (int i = 0; i < n; i++) {
        unsigned char c = bytes[i];
        if (c == 27)
            printf("ESC ");
        else if (c < 32)
            printf("Ctrl+%c(%d) ", 'A' + c - 1, c);
        else if (c == 127)
            printf("DEL(127) ");
        else
            printf("'%c' ", c);
    }
    printf("\n");
}

int main(void)
{
    struct termios normal, raw;
    tcgetattr(0, &normal);
    raw = normal;
    raw.c_lflag &= ~(ICANON | ECHO | ISIG);
    raw.c_iflag &= ~ICRNL;
    raw.c_cc[VMIN] = 1;
    raw.c_cc[VTIME] = 1; /* the bytes of one key come together */
    tcsetattr(0, TCSANOW, &raw);

    printf("Press keys (q ends):\n");
    for (;;) {
        unsigned char bytes[16];
        int n = read(0, bytes, sizeof bytes);
        if (n <= 0)
            break;
        if (n == 1 && bytes[0] == 'q')
            break;
        show(bytes, n);
    }
    tcsetattr(0, TCSANOW, &normal);

    printf("Type lines, Ctrl+D on an empty line ends:\n");
    char line[128];
    int lines = 0;
    while (fgets(line, sizeof line, stdin))
        lines++;
    printf("end of input after %d lines\n", lines);
    return 0;
}
