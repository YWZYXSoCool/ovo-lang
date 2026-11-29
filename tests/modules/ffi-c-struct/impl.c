#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

struct point { int x; double y; int8_t tag; bool visible; const char *name; };
struct node { long value; struct node *next; };

double point_norm(const struct point *p) { return sqrt(p->x * p->x + p->y * p->y); }
void point_scale(struct point *p, int k) { p->x *= k; p->y *= k; p->tag = -p->tag; p->visible = !p->visible; p->name = "scaled"; }
static struct point origin = { 0, 0.5, 7, true, "origin" };
struct point *point_origin(void) { return &origin; }
long list_sum(const struct node *n) { long s = 0; for (; n; n = n->next) s += n->value; return s; }
struct node *point_none(void) { return NULL; }
