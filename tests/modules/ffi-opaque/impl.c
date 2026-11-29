#include <stdlib.h>

typedef struct counter { long total; } counter;

counter *counter_new(void) { counter *c = malloc(sizeof *c); c->total = 0; return c; }
void counter_add(counter *c, int n) { c->total += n; }
long counter_total(const counter *c) { return c->total; }
counter *counter_none(void) { return NULL; }
