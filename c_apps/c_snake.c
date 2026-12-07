/* Snake, in a terminal: the arrow keys (or w a s d) steer, q quits.
 *
 * It shows the two things a full-screen program needs from a terminal:
 * - raw mode (termios): every key arrives at once, without Enter and without being shown;
 * - escape sequences: "\033[row;colH" moves the cursor, "\033[2J" clears the screen.
 * The same program runs in a Linux terminal. */
#include <stdio.h>
#include <stdlib.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

#define WIDTH 40
#define HEIGHT 18
#define MAX_LENGTH (WIDTH * HEIGHT)

static struct termios saved;

static void raw_mode(void)
{
    struct termios raw;
    tcgetattr(0, &saved);
    raw = saved;
    cfmakeraw(&raw);
    raw.c_cc[VMIN] = 0;  /* read() returns at once, */
    raw.c_cc[VTIME] = 0; /* with or without a key   */
    tcsetattr(0, TCSAFLUSH, &raw);
}

static void restore_mode(void)
{
    tcsetattr(0, TCSAFLUSH, &saved);
}

static void put(int x, int y, char c)
{
    /* +2: the screen counts from 1, and the border takes the first row and column. */
    printf("\033[%d;%dH%c", y + 2, x + 2, c);
}

/* The next key: 'U' 'D' 'L' 'R' for the arrows, the key itself otherwise, 0 if none. */
static int read_key(void)
{
    char c;
    if (read(0, &c, 1) != 1)
        return 0;
    if (c != '\033')
        return c;
    char seq[2];
    if (read(0, &seq[0], 1) != 1 || read(0, &seq[1], 1) != 1 || seq[0] != '[')
        return 0;
    switch (seq[1]) {
    case 'A': return 'U';
    case 'B': return 'D';
    case 'C': return 'R';
    case 'D': return 'L';
    }
    return 0;
}

int main(void)
{
    int xs[MAX_LENGTH], ys[MAX_LENGTH];
    int length = 3, dx = 1, dy = 0, score = 0;
    for (int i = 0; i < length; i++) {
        xs[i] = WIDTH / 2 - i;
        ys[i] = HEIGHT / 2;
    }
    srand(time(NULL));
    int food_x = rand() % WIDTH, food_y = rand() % HEIGHT;

    raw_mode();
    printf("\033[2J\033[1;1H+");
    for (int x = 0; x < WIDTH; x++) printf("-");
    printf("+");
    for (int y = 0; y < HEIGHT; y++) {
        printf("\033[%d;1H|\033[%d;%dH|", y + 2, y + 2, WIDTH + 2);
    }
    printf("\033[%d;1H+", HEIGHT + 2);
    for (int x = 0; x < WIDTH; x++) printf("-");
    printf("+");
    put(food_x, food_y, '*');

    int playing = 1;
    while (playing) {
        int key;
        while ((key = read_key()) != 0) {
            if ((key == 'U' || key == 'w') && dy == 0) { dx = 0; dy = -1; }
            if ((key == 'D' || key == 's') && dy == 0) { dx = 0; dy = 1; }
            if ((key == 'L' || key == 'a') && dx == 0) { dx = -1; dy = 0; }
            if ((key == 'R' || key == 'd') && dx == 0) { dx = 1; dy = 0; }
            if (key == 'q') playing = 0;
        }

        int head_x = xs[0] + dx, head_y = ys[0] + dy;
        if (head_x < 0 || head_x >= WIDTH || head_y < 0 || head_y >= HEIGHT)
            break;
        for (int i = 0; i < length; i++)
            if (xs[i] == head_x && ys[i] == head_y)
                playing = 0;

        int ate = head_x == food_x && head_y == food_y;
        if (!ate)
            put(xs[length - 1], ys[length - 1], ' ');
        else if (length < MAX_LENGTH)
            length++;
        for (int i = length - 1; i > 0; i--) {
            xs[i] = xs[i - 1];
            ys[i] = ys[i - 1];
        }
        xs[0] = head_x;
        ys[0] = head_y;
        put(head_x, head_y, '@');
        if (length > 1)
            put(xs[1], ys[1], 'o');
        if (ate) {
            score++;
            food_x = rand() % WIDTH;
            food_y = rand() % HEIGHT;
            put(food_x, food_y, '*');
        }
        printf("\033[%d;1HScore: %d   (arrows or w a s d, q quits)", HEIGHT + 3, score);
        fflush(stdout);
        usleep(150000);
    }

    restore_mode();
    printf("\033[%d;1H\nGame over. Score: %d\n", HEIGHT + 4, score);
    return 0;
}
