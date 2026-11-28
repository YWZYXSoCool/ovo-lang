#include "ovort.h"

#include <stdbool.h>
#include <stdio.h>

int64_t add_three(int64_t n) { return n + 3; }

bool is_even(int64_t n) { return n % 2 == 0; }

OvoStr *shout(OvoStr *text) { return ovo_str_concat(text, ovo_str_new("!", 1)); }

void log_line(OvoStr *text) { printf("log: %s\n", text->data); }
