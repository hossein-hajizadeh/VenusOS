/* Floating point: double and long double. The compiler puts doubles in the SSE registers and
 * printf uses the x87 ones for long double; the kernel saves both when it switches tasks. */
#include <stdio.h>

/* Square root by Newton's method: x = (x + n / x) / 2 until it settles. */
static double square_root(double n)
{
    double x = n;
    for (int i = 0; i < 40; i++)
        x = (x + n / x) / 2;
    return x;
}

int main(void)
{
    /* pi = 4 * (1 - 1/3 + 1/5 - 1/7 + ...), slowly: a long loop that the timer interrupts. */
    double pi = 0;
    for (long k = 0; k < 20000000; k++)
        pi += (k % 2 ? -4.0 : 4.0) / (2 * k + 1);
    printf("pi        = %.6f\n", pi);
    printf("sqrt(2)   = %.10f\n", square_root(2));
    printf("1/3       = %.15Lf (long double)\n", 1.0L / 3);
    printf("2.5 * 4.2 = %g\n", 2.5 * 4.2);
    return 0;
}
