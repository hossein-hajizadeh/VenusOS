/* The Mandelbrot set, drawn pixel by pixel on the whole screen.
 *
 *   c_mandelbrot         arrows move, + and - zoom, q ends
 *   c_mandelbrot zoom    flies into the picture by itself
 *
 * It draws as a Linux program does without a window system: /dev/fb0 is the screen, mmap puts
 * its memory into the program, and KDSETMODE keeps the text away meanwhile.
 */
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <termios.h>
#include <unistd.h>

/* From <linux/fb.h> and <linux/kd.h>, which musl does not bring. */
#define FBIOGET_VSCREENINFO 0x4600
#define FBIOGET_FSCREENINFO 0x4602
#define KDSETMODE 0x4B3A
#define KD_TEXT 0
#define KD_GRAPHICS 1

struct var_info {
    uint32_t width, height, virtual_width, virtual_height, x, y, bits_per_pixel;
    uint32_t others[33];
};

struct fix_info {
    char name[16];
    unsigned long address;
    uint32_t size, type, type_aux, visual;
    uint16_t steps[3];
    uint32_t line_length;
    unsigned long mmio_address;
    uint32_t others[4];
};

#define COLOURS 256

static uint8_t *screen;
static struct var_info var;
static struct fix_info fix;
static uint32_t palette[COLOURS];
static struct termios saved;

static double center_x = -0.6, center_y = 0.0, view_height = 2.4;

/* Take the screen and the keyboard. Fails without a terminal, as in the background (&). */
static int start(void)
{
    struct termios raw;
    if (tcgetattr(0, &saved) != 0 || ioctl(0, KDSETMODE, KD_GRAPHICS) != 0)
        return -1;
    raw = saved;
    raw.c_lflag &= ~(ICANON | ECHO); /* keys at once; Ctrl+C still ends the program */
    raw.c_cc[VMIN] = 0;
    raw.c_cc[VTIME] = 0;
    return tcsetattr(0, TCSANOW, &raw);
}

static void finish(void)
{
    ioctl(0, KDSETMODE, KD_TEXT);
    tcsetattr(0, TCSANOW, &saved);
}

/* A key if one was typed, else 0; the arrows as 'U' 'D' 'R' 'L'. */
static int read_key(void)
{
    char key[3];
    if (read(0, key, 1) != 1)
        return 0;
    if (key[0] == 27 && read(0, key + 1, 2) == 2 && key[1] == '[')
        return key[2] >= 'A' && key[2] <= 'D' ? "UDRL"[key[2] - 'A'] : 0;
    return key[0];
}

/* Dark blue, light blue, white, orange, dark red, and round again. */
static void make_palette(void)
{
    static const int stops[][3] = {
        {0, 7, 100}, {32, 107, 203}, {237, 255, 255}, {255, 170, 0}, {90, 10, 20}, {0, 7, 100},
    };
    int parts = sizeof stops / sizeof stops[0] - 1;
    for (int i = 0; i < COLOURS; i++) {
        int at = i * parts, part = at / COLOURS, rest = at % COLOURS;
        uint32_t colour = 0;
        for (int c = 0; c < 3; c++) {
            int from = stops[part][c], to = stops[part + 1][c];
            colour = colour << 8 | (uint32_t)(from + (to - from) * rest / COLOURS);
        }
        palette[i] = colour;
    }
}

static uint32_t colour_at(double cx, double cy, int limit)
{
    double x = 0, y = 0, xx = 0, yy = 0;
    int n = 0;
    while (n < limit && xx + yy < 16) {
        y = 2 * x * y + cy;
        x = xx - yy + cx;
        xx = x * x;
        yy = y * y;
        n++;
    }
    return n == limit ? 0 : palette[n * 5 % COLOURS];
}

/* Draw the view. Stops early if a key is typed, and returns that key. */
static int draw(void)
{
    double step = view_height / var.height;
    int limit = 120, bytes = var.bits_per_pixel / 8;
    for (double h = 2.4; h > view_height; h /= 2) /* deeper needs more rounds */
        limit += 35;
    for (uint32_t row = 0; row < var.height; row++) {
        uint8_t *out = screen + row * (size_t)fix.line_length;
        double cy = center_y + (row - var.height / 2.0) * step;
        for (uint32_t col = 0; col < var.width; col++, out += bytes) {
            uint32_t colour = colour_at(center_x + (col - var.width / 2.0) * step, cy, limit);
            memcpy(out, &colour, bytes);
        }
        int key = row % 16 == 0 ? read_key() : 0;
        if (key)
            return key;
    }
    return 0;
}

int main(int argc, char **argv)
{
    int flying = argc > 1 && strcmp(argv[1], "zoom") == 0;
    int fb = open("/dev/fb0", O_RDWR);
    if (fb < 0 || ioctl(fb, FBIOGET_VSCREENINFO, &var) != 0 ||
        ioctl(fb, FBIOGET_FSCREENINFO, &fix) != 0) {
        perror("/dev/fb0");
        return 1;
    }
    screen = mmap(NULL, fix.size, PROT_READ | PROT_WRITE, MAP_SHARED, fb, 0);
    if (screen == MAP_FAILED) {
        perror("mmap");
        return 1;
    }
    if (flying) {
        center_x = -0.743643887037151;
        center_y = 0.131825904205330;
    }
    make_palette();
    if (start() != 0) {
        perror("the terminal");
        return 1;
    }

    for (;;) {
        int key = draw();
        if (flying) {
            view_height *= 0.85;
            if (key == 'q' || view_height < 1e-11)
                break;
            continue;
        }
        while (key == 0) {
            usleep(10000);
            key = read_key();
        }
        double move = view_height / 5;
        switch (key) {
        case 'U': center_y -= move; break;
        case 'D': center_y += move; break;
        case 'L': center_x -= move; break;
        case 'R': center_x += move; break;
        case '+': case '=': view_height /= 1.5; break;
        case '-': view_height *= 1.5; break;
        }
        if (key == 'q')
            break;
    }

    finish();
    printf("%ux%u pixels, %u bits each\n", var.width, var.height, var.bits_per_pixel);
    return 0;
}
