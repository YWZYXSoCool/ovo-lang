/* Unicode-aware string operations for the ovo runtime.
 *
 * Each function reproduces the Rust std call the reference interpreter
 * makes: str::to_uppercase, str::to_lowercase, str::trim,
 * char::is_whitespace, and `{:?}` on a str (how strings nested in arrays,
 * structs and enums are displayed).
 *
 * Inputs are valid UTF-8 (ovo strings always are).
 */

#include "ovort.h"
#include "ovo_unicode.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* --- byte buffer ------------------------------------------------------- */

void ovo_buf_reserve(OvoBuf *buf, size_t extra) {
    if (buf->len + extra <= buf->cap) {
        return;
    }
    size_t cap = buf->cap == 0 ? 64 : buf->cap;
    while (cap < buf->len + extra) {
        cap *= 2;
    }
    char *data = realloc(buf->data, cap);
    if (data == NULL) {
        fputs("fatal: out of memory\n", stderr);
        exit(1);
    }
    buf->data = data;
    buf->cap = cap;
}

void ovo_buf_push(OvoBuf *buf, const char *bytes, size_t len) {
    ovo_buf_reserve(buf, len);
    memcpy(buf->data + buf->len, bytes, len);
    buf->len += len;
}

/* --- UTF-8 -------------------------------------------------------------- */

/* Decodes the scalar at `s[*i]` and advances `*i`. */
static uint32_t decode(const char *s, size_t *i) {
    const unsigned char *p = (const unsigned char *)s + *i;
    if (p[0] < 0x80) {
        *i += 1;
        return p[0];
    }
    if (p[0] < 0xE0) {
        *i += 2;
        return ((uint32_t)(p[0] & 0x1F) << 6) | (p[1] & 0x3F);
    }
    if (p[0] < 0xF0) {
        *i += 3;
        return ((uint32_t)(p[0] & 0x0F) << 12) | ((uint32_t)(p[1] & 0x3F) << 6) | (p[2] & 0x3F);
    }
    *i += 4;
    return ((uint32_t)(p[0] & 0x07) << 18) | ((uint32_t)(p[1] & 0x3F) << 12) |
           ((uint32_t)(p[2] & 0x3F) << 6) | (p[3] & 0x3F);
}

/* Decodes the scalar ending just before `s[*end]` and moves `*end` back. */
static uint32_t decode_back(const char *s, size_t *end) {
    size_t start = *end - 1;
    while (start > 0 && ((unsigned char)s[start] & 0xC0) == 0x80) {
        start--;
    }
    size_t i = start;
    uint32_t c = decode(s, &i);
    *end = start;
    return c;
}

static void encode(OvoBuf *out, uint32_t c) {
    char bytes[4];
    size_t len;
    if (c < 0x80) {
        bytes[0] = (char)c;
        len = 1;
    } else if (c < 0x800) {
        bytes[0] = (char)(0xC0 | (c >> 6));
        bytes[1] = (char)(0x80 | (c & 0x3F));
        len = 2;
    } else if (c < 0x10000) {
        bytes[0] = (char)(0xE0 | (c >> 12));
        bytes[1] = (char)(0x80 | ((c >> 6) & 0x3F));
        bytes[2] = (char)(0x80 | (c & 0x3F));
        len = 3;
    } else {
        bytes[0] = (char)(0xF0 | (c >> 18));
        bytes[1] = (char)(0x80 | ((c >> 12) & 0x3F));
        bytes[2] = (char)(0x80 | ((c >> 6) & 0x3F));
        bytes[3] = (char)(0x80 | (c & 0x3F));
        len = 4;
    }
    ovo_buf_push(out, bytes, len);
}

/* --- table lookups ------------------------------------------------------ */

static int in_ranges(const OvoRange *ranges, size_t count, uint32_t c) {
    size_t lo = 0;
    size_t hi = count;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        if (c < ranges[mid].lo) {
            hi = mid;
        } else if (c > ranges[mid].hi) {
            lo = mid + 1;
        } else {
            return 1;
        }
    }
    return 0;
}

static const OvoCaseMap *find_mapping(const OvoCaseMap *map, size_t count, uint32_t c) {
    size_t lo = 0;
    size_t hi = count;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        if (c < map[mid].from) {
            hi = mid;
        } else if (c > map[mid].from) {
            lo = mid + 1;
        } else {
            return &map[mid];
        }
    }
    return NULL;
}

static void push_mapped(OvoBuf *out, const OvoCaseMap *map, size_t count, uint32_t c) {
    const OvoCaseMap *entry = find_mapping(map, count, c);
    if (entry == NULL) {
        encode(out, c);
        return;
    }
    for (uint32_t k = 0; k < entry->len; k++) {
        encode(out, entry->to[k]);
    }
}

int ovo_char_is_whitespace(uint32_t c) {
    return in_ranges(ovo_whitespace_ranges, ovo_whitespace_count, c);
}

/* --- operations --------------------------------------------------------- */

void ovo_utf8_upper(const char *s, size_t len, OvoBuf *out) {
    size_t i = 0;
    while (i < len) {
        push_mapped(out, ovo_upper_map, ovo_upper_count, decode(s, &i));
    }
}

/* Rust's case_ignorable_then_cased: skip case-ignorable characters and
 * report whether the next one is cased. */
static int cased_before(const char *s, size_t end) {
    while (end > 0) {
        uint32_t c = decode_back(s, &end);
        if (!in_ranges(ovo_case_ignorable_ranges, ovo_case_ignorable_count, c)) {
            return in_ranges(ovo_cased_ranges, ovo_cased_count, c);
        }
    }
    return 0;
}

static int cased_after(const char *s, size_t start, size_t len) {
    while (start < len) {
        uint32_t c = decode(s, &start);
        if (!in_ranges(ovo_case_ignorable_ranges, ovo_case_ignorable_count, c)) {
            return in_ranges(ovo_cased_ranges, ovo_cased_count, c);
        }
    }
    return 0;
}

void ovo_utf8_lower(const char *s, size_t len, OvoBuf *out) {
    size_t i = 0;
    while (i < len) {
        size_t start = i;
        uint32_t c = decode(s, &i);
        if (c == 0x03A3) {
            /* Capital sigma becomes final sigma at the end of a word. */
            int word_final = cased_before(s, start) && !cased_after(s, i, len);
            encode(out, word_final ? 0x03C2 : 0x03C3);
        } else {
            push_mapped(out, ovo_lower_map, ovo_lower_count, c);
        }
    }
}

void ovo_utf8_trim(const char *s, size_t len, size_t *start, size_t *trimmed_len) {
    size_t begin = 0;
    while (begin < len) {
        size_t next = begin;
        if (!ovo_char_is_whitespace(decode(s, &next))) {
            break;
        }
        begin = next;
    }
    size_t end = len;
    while (end > begin) {
        size_t prev = end;
        if (!ovo_char_is_whitespace(decode_back(s, &prev))) {
            break;
        }
        end = prev;
    }
    *start = begin;
    *trimmed_len = end - begin;
}

int ovo_utf8_all_whitespace(const char *s, size_t len) {
    if (len == 0) {
        return 0;
    }
    size_t i = 0;
    while (i < len) {
        if (!ovo_char_is_whitespace(decode(s, &i))) {
            return 0;
        }
    }
    return 1;
}

void ovo_utf8_debug_quote(const char *s, size_t len, OvoBuf *out) {
    ovo_buf_push(out, "\"", 1);
    size_t i = 0;
    while (i < len) {
        size_t start = i;
        uint32_t c = decode(s, &i);
        switch (c) {
        case 0x00: ovo_buf_push(out, "\\0", 2); continue;
        case 0x09: ovo_buf_push(out, "\\t", 2); continue;
        case 0x0A: ovo_buf_push(out, "\\n", 2); continue;
        case 0x0D: ovo_buf_push(out, "\\r", 2); continue;
        case 0x22: ovo_buf_push(out, "\\\"", 2); continue;
        case 0x5C: ovo_buf_push(out, "\\\\", 2); continue;
        default: break;
        }
        if (in_ranges(ovo_escape_ranges, ovo_escape_count, c)) {
            char text[16];
            int n = snprintf(text, sizeof text, "\\u{%x}", (unsigned)c);
            ovo_buf_push(out, text, (size_t)n);
        } else {
            ovo_buf_push(out, s + start, i - start);
        }
    }
    ovo_buf_push(out, "\"", 1);
}
