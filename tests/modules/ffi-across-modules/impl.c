struct span { int start; int end; };
int span_length(const struct span *s) { return s->end - s->start; }
void repeat(int times, void (*f)(void *), void *data) { for (int i = 0; i < times; i++) f(data); }
