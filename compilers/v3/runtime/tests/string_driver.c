/* Reads one hex-encoded UTF-8 string per line and prints, hex-encoded, its
 * upper, lower, trim, whitespace? ("1"/"0") and debug-quoted forms, one per
 * line. */

#include "../ovort.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void put_hex(const char *s, size_t len) {
    static const char digits[] = "0123456789abcdef";
    for (size_t i = 0; i < len; i++) {
        unsigned char b = (unsigned char)s[i];
        putchar(digits[b >> 4]);
        putchar(digits[b & 15]);
    }
    putchar('\n');
}

static int hex_value(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    return -1;
}

int main(void) {
    OvoBuf line = {0};
    OvoBuf text = {0};
    OvoBuf out = {0};
    int ch;
    for (;;) {
        line.len = 0;
        while ((ch = getchar()) != EOF && ch != '\n') {
            char c = (char)ch;
            ovo_buf_push(&line, &c, 1);
        }
        if (ch == EOF && line.len == 0) {
            break;
        }
        text.len = 0;
        for (size_t i = 0; i + 1 < line.len; i += 2) {
            char b = (char)(hex_value(line.data[i]) * 16 + hex_value(line.data[i + 1]));
            ovo_buf_push(&text, &b, 1);
        }
        out.len = 0;
        ovo_utf8_upper(text.data, text.len, &out);
        put_hex(out.data, out.len);
        out.len = 0;
        ovo_utf8_lower(text.data, text.len, &out);
        put_hex(out.data, out.len);
        size_t start = 0;
        size_t trimmed = 0;
        ovo_utf8_trim(text.data, text.len, &start, &trimmed);
        put_hex(text.data + start, trimmed);
        puts(ovo_utf8_all_whitespace(text.data, text.len) ? "1" : "0");
        out.len = 0;
        ovo_utf8_debug_quote(text.data, text.len, &out);
        put_hex(out.data, out.len);
        if (ch == EOF) {
            break;
        }
    }
    free(line.data);
    free(text.data);
    free(out.data);
    return 0;
}
