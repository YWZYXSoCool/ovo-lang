#include <stdbool.h>

/* C calls back into ovo, handing back the ovo value it was given. */
int apply_twice(int (*f)(int, void *), int x, void *data) { return f(f(x, data), data); }
void each_digit(long n, void (*visit)(int digit, void *data), void *data) {
    if (n >= 10) each_digit(n / 10, visit, data);
    visit((int)(n % 10), data);
}
