/* Core of the ovo runtime library: memory, strings, arrays, output, the
 * shadow call stack and runtime errors. Every observable behavior (output
 * bytes, error text, exit status) mirrors the reference interpreter in
 * src/interp.rs and src/error.rs.
 */

#define _POSIX_C_SOURCE 200809L

#include "ovort.h"

#define GC_THREADS
#include <gc.h>
#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <spawn.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

/* --- program description, defined by generated code --------------------- */

/* The program's source files (the main file first, then included ones),
 * for rendering runtime errors. A `line` passed to the runtime packs the
 * file index in its high 32 bits: line = file * 2^32 + line_in_file. */
extern const int64_t ovo_source_count;
extern const char *const ovo_source_paths[];
extern const char *const ovo_source_texts[];
extern const int64_t ovo_source_lens[];
/* 1 when `main` takes the (array string) argument. */
extern const int32_t ovo_main_takes_args;
void ovo_entry(OvoArray *args);

/* --- memory --------------------------------------------------------------- */

void *ovo_alloc(int64_t size) {
    void *p = GC_malloc((size_t)(size > 0 ? size : 1));
    if (p == NULL) {
        fputs("fatal: out of memory\n", stderr);
        exit(1);
    }
    return p;
}

/* Memory that never holds pointers (string bytes). */
static void *alloc_atomic(size_t size) {
    void *p = GC_malloc_atomic(size > 0 ? size : 1);
    if (p == NULL) {
        fputs("fatal: out of memory\n", stderr);
        exit(1);
    }
    return p;
}

/* --- shadow call stack ----------------------------------------------------- */

#define DEPTH_LIMIT 20000
#define TRACE_LIMIT 32

typedef struct {
    const char *function;
    int64_t line; /* 0: no call site (main) */
    int64_t col;
} Frame;

static Frame frames[DEPTH_LIMIT];
static int64_t depth = 0;

/* --- runtime errors -------------------------------------------------------- */

static int64_t location_file(int64_t packed) {
    int64_t file = packed >> 32;
    return file < ovo_source_count ? file : 0;
}

static int64_t location_line(int64_t packed) {
    return packed & 0xFFFFFFFF;
}

/* Line `line` (1-based) of source `file` as Rust's str::lines splits it. */
static int source_line(int64_t file, int64_t line, const char **start, size_t *len) {
    if (line < 1) {
        return 0;
    }
    const char *p = ovo_source_texts[file];
    const char *end = p + ovo_source_lens[file];
    int64_t current = 1;
    while (current < line) {
        const char *newline = memchr(p, '\n', (size_t)(end - p));
        if (newline == NULL) {
            return 0;
        }
        p = newline + 1;
        current++;
    }
    if (p == end) {
        return 0; /* a trailing newline does not start another line */
    }
    const char *newline = memchr(p, '\n', (size_t)(end - p));
    size_t length = newline == NULL ? (size_t)(end - p) : (size_t)(newline - p);
    if (newline != NULL && length > 0 && p[length - 1] == '\r') {
        length--;
    }
    *start = p;
    *len = length;
    return 1;
}

static size_t utf8_chars(const char *s, size_t len) {
    size_t count = 0;
    for (size_t i = 0; i < len; i++) {
        if (((unsigned char)s[i] & 0xC0) != 0x80) {
            count++;
        }
    }
    return count;
}

static void write_snippet(FILE *out, int64_t file, int64_t line, int64_t col) {
    const char *text;
    size_t len;
    if (!source_line(file, line, &text, &len)) {
        return;
    }
    fwrite(text, 1, len, out);
    fputc('\n', out);
    int64_t width = (int64_t)utf8_chars(text, len);
    int64_t target = (col < width + 1 ? col : width + 1) - 1;
    int64_t used = 0;
    for (size_t i = 0; i < len && used < target; i++) {
        if (((unsigned char)text[i] & 0xC0) == 0x80) {
            continue;
        }
        fputc(text[i] == '\t' ? '\t' : ' ', out);
        used++;
    }
    fputs("^\n", out);
}

_Noreturn static void fail(const char *message, int64_t line, int64_t col) {
    fflush(stdout);
    if (line > 0) {
        int64_t file = location_file(line);
        fprintf(stderr, "%s:%" PRId64 ":%" PRId64 ": runtime error: %s\n", ovo_source_paths[file],
                location_line(line), col, message);
        write_snippet(stderr, file, location_line(line), col);
    } else {
        fprintf(stderr, "%s: runtime error: %s\n", ovo_source_paths[0], message);
    }
    int64_t shown = 0;
    for (int64_t i = depth - 1; i >= 0 && shown < TRACE_LIMIT; i--, shown++) {
        if (frames[i].line > 0) {
            fprintf(stderr, "  in function '%s' (called at %s:%" PRId64 ":%" PRId64 ")\n",
                    frames[i].function, ovo_source_paths[location_file(frames[i].line)],
                    location_line(frames[i].line), frames[i].col);
        } else {
            fprintf(stderr, "  in function '%s'\n", frames[i].function);
        }
    }
    if (depth > shown) {
        fprintf(stderr, "  ... (%" PRId64 " more call frame(s))\n", depth - shown);
    }
    fflush(stderr);
    exit(1);
}

_Noreturn void ovo_panic(const char *message, int64_t line, int64_t col) {
    fail(message, line, col);
}

_Noreturn static void failf(int64_t line, int64_t col, const char *format, ...) {
    char message[512];
    va_list args;
    va_start(args, format);
    vsnprintf(message, sizeof message, format, args);
    va_end(args);
    fail(message, line, col);
}

void ovo_push_frame(const char *function, int64_t line, int64_t col) {
    if (depth >= DEPTH_LIMIT) {
        fail("call stack limit exceeded", line, col);
    }
    frames[depth].function = function;
    frames[depth].line = line;
    frames[depth].col = col;
    depth++;
}

void ovo_pop_frame(void) {
    depth--;
}

/* --- integers -------------------------------------------------------------- */

_Noreturn void ovo_overflow(int64_t line, int64_t col) {
    fail("integer overflow", line, col);
}

int64_t ovo_div_i64(int64_t a, int64_t b, int64_t line, int64_t col) {
    if (b == 0) {
        fail("division by zero", line, col);
    }
    if (a == INT64_MIN && b == -1) {
        ovo_overflow(line, col);
    }
    return a / b;
}

int64_t ovo_rem_i64(int64_t a, int64_t b, int64_t line, int64_t col) {
    if (b == 0) {
        fail("division by zero", line, col);
    }
    if (a == INT64_MIN && b == -1) {
        ovo_overflow(line, col);
    }
    return a % b;
}

double ovo_rem_f64(double a, double b) {
    return fmod(a, b);
}

/* --- strings ---------------------------------------------------------------- */

OvoStr *ovo_str_new(const char *bytes, int64_t len) {
    OvoStr *s = alloc_atomic(sizeof(OvoStr) + (size_t)len + 1);
    s->bytes = len;
    s->chars = (int64_t)utf8_chars(bytes, (size_t)len);
    memcpy(s->data, bytes, (size_t)len);
    s->data[len] = '\0';
    return s;
}

static OvoStr *str_from_buf(const OvoBuf *buf) {
    return ovo_str_new(buf->data == NULL ? "" : buf->data, (int64_t)buf->len);
}

OvoStr *ovo_str_concat(const OvoStr *a, const OvoStr *b) {
    OvoStr *s = alloc_atomic(sizeof(OvoStr) + (size_t)(a->bytes + b->bytes) + 1);
    s->bytes = a->bytes + b->bytes;
    s->chars = a->chars + b->chars;
    memcpy(s->data, a->data, (size_t)a->bytes);
    memcpy(s->data + a->bytes, b->data, (size_t)b->bytes);
    s->data[s->bytes] = '\0';
    return s;
}

OvoStr *ovo_str_join_parts(int64_t count, OvoStr *const *parts) {
    int64_t bytes = 0;
    for (int64_t i = 0; i < count; i++) {
        bytes += parts[i]->bytes;
    }
    OvoStr *s = alloc_atomic(sizeof(OvoStr) + (size_t)bytes + 1);
    s->bytes = bytes;
    s->chars = 0;
    char *p = s->data;
    for (int64_t i = 0; i < count; i++) {
        memcpy(p, parts[i]->data, (size_t)parts[i]->bytes);
        p += parts[i]->bytes;
        s->chars += parts[i]->chars;
    }
    *p = '\0';
    return s;
}

/* Byte-wise order equals Rust's str order (UTF-8 preserves code point
 * order). Returns <0, 0 or >0. */
int32_t ovo_str_cmp(const OvoStr *a, const OvoStr *b) {
    int64_t n = a->bytes < b->bytes ? a->bytes : b->bytes;
    int c = memcmp(a->data, b->data, (size_t)n);
    if (c != 0) {
        return c < 0 ? -1 : 1;
    }
    return a->bytes < b->bytes ? -1 : (a->bytes > b->bytes ? 1 : 0);
}

int32_t ovo_str_eq(const OvoStr *a, const OvoStr *b) {
    return a->bytes == b->bytes && memcmp(a->data, b->data, (size_t)a->bytes) == 0;
}

/* --- display ---------------------------------------------------------------- */

OvoStr *ovo_show_int(int64_t value) {
    char text[32];
    int n = snprintf(text, sizeof text, "%" PRId64, value);
    return ovo_str_new(text, n);
}

OvoStr *ovo_show_float(double value) {
    char text[OVO_F64_BUF];
    size_t n = ovo_format_f64(value, text);
    return ovo_str_new(text, (int64_t)n);
}

OvoStr *ovo_show_bool(int32_t value) {
    return value ? ovo_str_new("true", 4) : ovo_str_new("false", 5);
}

OvoStr *ovo_show_unit(void) {
    return ovo_str_new("()", 2);
}

/* A string nested inside an array, struct or enum. */
OvoStr *ovo_show_nested_str(const OvoStr *value) {
    OvoBuf buf = {0};
    ovo_utf8_debug_quote(value->data, (size_t)value->bytes, &buf);
    OvoStr *s = str_from_buf(&buf);
    free(buf.data);
    return s;
}

/* --- arrays ----------------------------------------------------------------- */

OvoArray *ovo_array_new(int64_t elem_size, int64_t count) {
    OvoArray *array = ovo_alloc(sizeof(OvoArray));
    array->len = count;
    array->cap = count;
    array->data = count > 0 ? ovo_alloc(elem_size * count) : NULL;
    return array;
}

void *ovo_array_push_slot(OvoArray *array, int64_t elem_size) {
    if (array->len == array->cap) {
        int64_t cap = array->cap < 4 ? 4 : array->cap * 2;
        char *data = ovo_alloc(elem_size * cap);
        if (array->len > 0) {
            memcpy(data, array->data, (size_t)(elem_size * array->len));
        }
        array->data = data;
        array->cap = cap;
    }
    void *slot = array->data + elem_size * array->len;
    array->len++;
    return slot;
}

void *ovo_array_slot(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                     int64_t col) {
    if (index < 0) {
        failf(line, col, "array index %" PRId64 " is out of bounds", index);
    }
    if (index >= array->len) {
        failf(line, col, "array index %" PRId64 " is out of bounds (length %" PRId64 ")", index,
              array->len);
    }
    return array->data + elem_size * index;
}

/* --- output ----------------------------------------------------------------- */

/* Expands `{}` placeholders like format_template in src/interp.rs. */
static void format_template(const OvoStr *template, int64_t count, OvoStr *const *args,
                            OvoBuf *out, int64_t line, int64_t col) {
    int64_t used = 0;
    const char *p = template->data;
    const char *end = p + template->bytes;
    while (p < end) {
        char c = *p++;
        if (c == '{') {
            if (p < end && *p == '{') {
                p++;
                ovo_buf_push(out, "{", 1);
            } else if (p < end && *p == '}') {
                p++;
                if (used >= count) {
                    failf(line, col,
                          "not enough arguments for format string: placeholder %" PRId64
                          " has no argument",
                          used + 1);
                }
                ovo_buf_push(out, args[used]->data, (size_t)args[used]->bytes);
                used++;
            } else {
                fail("unmatched '{' in format string; use '{{' for a literal brace", line, col);
            }
        } else if (c == '}') {
            if (p < end && *p == '}') {
                p++;
                ovo_buf_push(out, "}", 1);
            } else {
                fail("unmatched '}' in format string; use '}}' for a literal brace", line, col);
            }
        } else {
            ovo_buf_push(out, &c, 1);
        }
    }
    if (used != count) {
        failf(line, col,
              "format string has %" PRId64 " placeholder(s) but %" PRId64
              " argument(s) were given",
              used, count);
    }
}

/* print/println/eprint/eprintln. `args` are the arguments' display
 * strings. */
void ovo_print(const OvoStr *template, int64_t count, OvoStr *const *args, int32_t newline,
               int32_t to_stderr, int64_t line, int64_t col) {
    OvoBuf buf = {0};
    format_template(template, count, args, &buf, line, col);
    if (newline) {
        ovo_buf_push(&buf, "\n", 1);
    }
    if (to_stderr) {
        fflush(stdout);
        fwrite(buf.data, 1, buf.len, stderr);
        fflush(stderr);
    } else {
        fwrite(buf.data, 1, buf.len, stdout);
    }
    free(buf.data);
}

_Noreturn void ovo_exit(int64_t status, int64_t line, int64_t col) {
    if (status < 0 || status > 255) {
        failf(line, col, "exit status must be between 0 and 255, found %" PRId64, status);
    }
    fflush(stdout);
    fflush(stderr);
    exit((int)status);
}

/* --- entry ------------------------------------------------------------------ */

typedef struct {
    int argc;
    char **argv;
} EntryArgs;

static void *run_program(void *raw) {
    EntryArgs *entry = raw;
    OvoArray *args = NULL;
    if (ovo_main_takes_args) {
        int64_t count = entry->argc > 1 ? entry->argc - 1 : 0;
        args = ovo_array_new((int64_t)sizeof(OvoStr *), count);
        for (int64_t i = 0; i < count; i++) {
            const char *text = entry->argv[i + 1];
            ((OvoStr **)args->data)[i] = ovo_str_new(text, (int64_t)strlen(text));
        }
    }
    ovo_push_frame("main", 0, 0);
    ovo_entry(args);
    ovo_pop_frame();
    fflush(stdout);
    return NULL;
}

int main(int argc, char **argv) {
    GC_INIT();
    GC_allow_register_threads();
    static char out_buffer[1 << 16];
    setvbuf(stdout, out_buffer, _IOFBF, sizeof out_buffer);
    EntryArgs entry = {argc, argv};
    /* Same evaluation stack size as the interpreter's thread. */
    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setstacksize(&attr, (size_t)256 * 1024 * 1024);
    pthread_t thread;
    if (GC_pthread_create(&thread, &attr, run_program, &entry) != 0) {
        fputs("fatal: cannot start program thread\n", stderr);
        return 1;
    }
    GC_pthread_join(thread, NULL);
    return 0;
}

/* --- builtins ----------------------------------------------------------------- */

static OvoStr *str_from_bytes(const char *bytes, size_t len) {
    return ovo_str_new(bytes, (int64_t)len);
}

static OvoArray *array_of_ptrs(int64_t count) {
    return ovo_array_new((int64_t)sizeof(void *), count);
}

static void array_append_ptr(OvoArray *array, void *value) {
    *(void **)ovo_array_push_slot(array, (int64_t)sizeof(void *)) = value;
}

/* `{:?}` of a string, as a C string, for error messages. */
static const char *debug_c(const OvoStr *s) {
    OvoBuf buf = {0};
    ovo_utf8_debug_quote(s->data, (size_t)s->bytes, &buf);
    ovo_buf_push(&buf, "", 1);
    char *copy = alloc_atomic(buf.len);
    memcpy(copy, buf.data, buf.len);
    free(buf.data);
    return copy;
}

int64_t ovo_abs_i64(int64_t value, int64_t line, int64_t col) {
    if (value == INT64_MIN) {
        ovo_overflow(line, col);
    }
    return value < 0 ? -value : value;
}

OvoStr *ovo_str_upper(const OvoStr *s) {
    OvoBuf buf = {0};
    ovo_utf8_upper(s->data, (size_t)s->bytes, &buf);
    OvoStr *result = str_from_buf(&buf);
    free(buf.data);
    return result;
}

OvoStr *ovo_str_lower(const OvoStr *s) {
    OvoBuf buf = {0};
    ovo_utf8_lower(s->data, (size_t)s->bytes, &buf);
    OvoStr *result = str_from_buf(&buf);
    free(buf.data);
    return result;
}

OvoStr *ovo_str_trim(const OvoStr *s) {
    size_t start = 0;
    size_t len = 0;
    ovo_utf8_trim(s->data, (size_t)s->bytes, &start, &len);
    return str_from_bytes(s->data + start, len);
}

int32_t ovo_str_all_whitespace(const OvoStr *s) {
    return ovo_utf8_all_whitespace(s->data, (size_t)s->bytes);
}

/* Byte offset of the first `needle` in `s` at or after `from`, or -1. */
static int64_t find(const OvoStr *s, const OvoStr *needle, int64_t from) {
    if (needle->bytes == 0) {
        return from;
    }
    for (int64_t i = from; i + needle->bytes <= s->bytes; i++) {
        if (memcmp(s->data + i, needle->data, (size_t)needle->bytes) == 0) {
            return i;
        }
    }
    return -1;
}

int32_t ovo_str_contains(const OvoStr *s, const OvoStr *needle) {
    return find(s, needle, 0) >= 0;
}

int32_t ovo_str_starts_with(const OvoStr *s, const OvoStr *prefix) {
    return prefix->bytes <= s->bytes && memcmp(s->data, prefix->data, (size_t)prefix->bytes) == 0;
}

int32_t ovo_str_ends_with(const OvoStr *s, const OvoStr *suffix) {
    return suffix->bytes <= s->bytes &&
           memcmp(s->data + s->bytes - suffix->bytes, suffix->data, (size_t)suffix->bytes) == 0;
}

OvoArray *ovo_str_split(const OvoStr *s, const OvoStr *separator, int64_t line, int64_t col) {
    if (separator->bytes == 0) {
        fail("split separator cannot be empty", line, col);
    }
    OvoArray *parts = array_of_ptrs(0);
    int64_t start = 0;
    for (;;) {
        int64_t at = find(s, separator, start);
        if (at < 0) {
            array_append_ptr(parts, str_from_bytes(s->data + start, (size_t)(s->bytes - start)));
            return parts;
        }
        array_append_ptr(parts, str_from_bytes(s->data + start, (size_t)(at - start)));
        start = at + separator->bytes;
    }
}

OvoStr *ovo_str_join(const OvoArray *items, const OvoStr *separator) {
    OvoBuf buf = {0};
    OvoStr **strings = (OvoStr **)items->data;
    for (int64_t i = 0; i < items->len; i++) {
        if (i > 0) {
            ovo_buf_push(&buf, separator->data, (size_t)separator->bytes);
        }
        ovo_buf_push(&buf, strings[i]->data, (size_t)strings[i]->bytes);
    }
    OvoStr *result = str_from_buf(&buf);
    free(buf.data);
    return result;
}

OvoStr *ovo_str_replace(const OvoStr *s, const OvoStr *from, const OvoStr *to, int64_t line,
                        int64_t col) {
    if (from->bytes == 0) {
        fail("replace source cannot be empty", line, col);
    }
    OvoBuf buf = {0};
    int64_t start = 0;
    for (;;) {
        int64_t at = find(s, from, start);
        if (at < 0) {
            ovo_buf_push(&buf, s->data + start, (size_t)(s->bytes - start));
            break;
        }
        ovo_buf_push(&buf, s->data + start, (size_t)(at - start));
        ovo_buf_push(&buf, to->data, (size_t)to->bytes);
        start = at + from->bytes;
    }
    OvoStr *result = str_from_buf(&buf);
    free(buf.data);
    return result;
}

static size_t utf8_width(unsigned char lead) {
    return lead < 0x80 ? 1 : lead < 0xE0 ? 2 : lead < 0xF0 ? 3 : 4;
}

OvoArray *ovo_str_chars(const OvoStr *s) {
    OvoArray *items = array_of_ptrs(0);
    for (int64_t i = 0; i < s->bytes;) {
        size_t width = utf8_width((unsigned char)s->data[i]);
        array_append_ptr(items, str_from_bytes(s->data + i, width));
        i += (int64_t)width;
    }
    return items;
}

OvoArray *ovo_str_bytes(const OvoStr *s) {
    OvoArray *items = ovo_array_new(8, s->bytes);
    for (int64_t i = 0; i < s->bytes; i++) {
        ((int64_t *)items->data)[i] = (unsigned char)s->data[i];
    }
    return items;
}

int64_t ovo_str_ord(const OvoStr *s, int64_t line, int64_t col) {
    if (s->chars != 1) {
        failf(line, col, "ord expects a single-character string, found %" PRId64 " character(s)",
              s->chars);
    }
    const unsigned char *p = (const unsigned char *)s->data;
    switch (s->bytes) {
    case 1: return p[0];
    case 2: return ((p[0] & 0x1F) << 6) | (p[1] & 0x3F);
    case 3: return ((p[0] & 0x0F) << 12) | ((p[1] & 0x3F) << 6) | (p[2] & 0x3F);
    default:
        return ((int64_t)(p[0] & 0x07) << 18) | ((p[1] & 0x3F) << 12) | ((p[2] & 0x3F) << 6) |
               (p[3] & 0x3F);
    }
}

OvoStr *ovo_chr(int64_t code, int64_t line, int64_t col) {
    if (code < 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
        failf(line, col, "chr expects a Unicode scalar value, found %" PRId64, code);
    }
    char bytes[4];
    size_t len;
    uint32_t c = (uint32_t)code;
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
    return str_from_bytes(bytes, len);
}

/* i64::from_str: optional sign, then one or more ASCII digits. */
int64_t ovo_parse_int(const OvoStr *s, int64_t line, int64_t col) {
    const char *p = s->data;
    const char *end = p + s->bytes;
    int negative = 0;
    if (p < end && (*p == '+' || *p == '-')) {
        negative = *p == '-';
        p++;
    }
    if (p == end) {
        goto bad;
    }
    int64_t value = 0;
    for (; p < end; p++) {
        if (*p < '0' || *p > '9') {
            goto bad;
        }
        int digit = *p - '0';
        if (negative) {
            if (value < (INT64_MIN + digit) / 10) {
                goto bad;
            }
            value = value * 10 - digit;
        } else {
            if (value > (INT64_MAX - digit) / 10) {
                goto bad;
            }
            value = value * 10 + digit;
        }
    }
    return value;
bad:
    failf(line, col, "cannot parse %s as int", debug_c(s));
}

static int ascii_lower_equals(const char *p, size_t len, const char *word) {
    size_t n = strlen(word);
    if (len != n) {
        return 0;
    }
    for (size_t i = 0; i < n; i++) {
        char c = p[i];
        if (c >= 'A' && c <= 'Z') {
            c = (char)(c - 'A' + 'a');
        }
        if (c != word[i]) {
            return 0;
        }
    }
    return 1;
}

/* f64::from_str: [sign] (inf | infinity | nan | digits[.digits][(e|E)[sign]digits]),
 * case-insensitive words, at least one mantissa digit, nothing else. */
double ovo_parse_float(const OvoStr *s, int64_t line, int64_t col) {
    const char *p = s->data;
    const char *end = p + s->bytes;
    const char *body = p;
    if (body < end && (*body == '+' || *body == '-')) {
        body++;
    }
    size_t rest = (size_t)(end - body);
    int negative = body > p && *p == '-';
    if (ascii_lower_equals(body, rest, "inf") || ascii_lower_equals(body, rest, "infinity")) {
        return negative ? -INFINITY : INFINITY;
    }
    if (ascii_lower_equals(body, rest, "nan")) {
        return NAN;
    }
    const char *q = body;
    int digits = 0;
    while (q < end && *q >= '0' && *q <= '9') {
        q++;
        digits++;
    }
    if (q < end && *q == '.') {
        q++;
        while (q < end && *q >= '0' && *q <= '9') {
            q++;
            digits++;
        }
    }
    if (digits == 0) {
        goto bad;
    }
    if (q < end && (*q == 'e' || *q == 'E')) {
        q++;
        if (q < end && (*q == '+' || *q == '-')) {
            q++;
        }
        int exponent_digits = 0;
        while (q < end && *q >= '0' && *q <= '9') {
            q++;
            exponent_digits++;
        }
        if (exponent_digits == 0) {
            goto bad;
        }
    }
    if (q != end) {
        goto bad;
    }
    return strtod(s->data, NULL);
bad:
    failf(line, col, "cannot parse %s as float", debug_c(s));
}

int64_t ovo_to_int(double value, int64_t line, int64_t col) {
    if (!isfinite(value)) {
        char text[OVO_F64_BUF];
        ovo_format_f64(value, text);
        failf(line, col, "cannot convert %s to int: not a finite float", text);
    }
    double truncated = trunc(value);
    if (truncated < -9223372036854775808.0 || truncated >= 9223372036854775808.0) {
        char text[OVO_F64_BUF];
        ovo_format_f64(value, text);
        failf(line, col, "cannot convert %s to int: out of range", text);
    }
    return (int64_t)truncated;
}

/* Rust's io::Error display: "<strerror> (os error N)". */
static const char *os_error(int code) {
    static char text[256];
    snprintf(text, sizeof text, "%s (os error %d)", strerror(code), code);
    return text;
}

static int valid_utf8(const unsigned char *s, size_t len) {
    size_t i = 0;
    while (i < len) {
        unsigned char c = s[i];
        size_t width;
        uint32_t min;
        if (c < 0x80) {
            i++;
            continue;
        } else if (c >= 0xC2 && c <= 0xDF) {
            width = 2;
            min = 0x80;
        } else if (c >= 0xE0 && c <= 0xEF) {
            width = 3;
            min = 0x800;
        } else if (c >= 0xF0 && c <= 0xF4) {
            width = 4;
            min = 0x10000;
        } else {
            return 0;
        }
        if (i + width > len) {
            return 0;
        }
        uint32_t code = c & (0x7F >> width);
        for (size_t k = 1; k < width; k++) {
            if ((s[i + k] & 0xC0) != 0x80) {
                return 0;
            }
            code = (code << 6) | (s[i + k] & 0x3F);
        }
        if (code < min || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF)) {
            return 0;
        }
        i += width;
    }
    return 1;
}

OvoStr *ovo_read_file(const OvoStr *path, int64_t line, int64_t col) {
    FILE *file = fopen(path->data, "rb");
    if (file == NULL) {
        failf(line, col, "cannot read file '%s': %s", path->data, os_error(errno));
    }
    OvoBuf buf = {0};
    char chunk[65536];
    size_t n;
    while ((n = fread(chunk, 1, sizeof chunk, file)) > 0) {
        ovo_buf_push(&buf, chunk, n);
    }
    if (ferror(file)) {
        int code = errno;
        fclose(file);
        failf(line, col, "cannot read file '%s': %s", path->data, os_error(code));
    }
    fclose(file);
    if (!valid_utf8((const unsigned char *)buf.data, buf.len)) {
        failf(line, col, "cannot read file '%s': stream did not contain valid UTF-8", path->data);
    }
    OvoStr *result = str_from_buf(&buf);
    free(buf.data);
    return result;
}

static void write_bytes(const OvoStr *path, const OvoStr *text, const char *mode,
                        const char *what, int64_t line, int64_t col) {
    FILE *file = fopen(path->data, mode);
    if (file == NULL) {
        failf(line, col, "cannot %s '%s': %s", what, path->data, os_error(errno));
    }
    if (fwrite(text->data, 1, (size_t)text->bytes, file) != (size_t)text->bytes ||
        fclose(file) != 0) {
        failf(line, col, "cannot %s '%s': %s", what, path->data, os_error(errno));
    }
}

void ovo_write_file(const OvoStr *path, const OvoStr *text, int64_t line, int64_t col) {
    write_bytes(path, text, "wb", "write file", line, col);
}

void ovo_append_file(const OvoStr *path, const OvoStr *text, int64_t line, int64_t col) {
    write_bytes(path, text, "ab", "append to file", line, col);
}

OvoArray *ovo_read_lines(const OvoStr *path, int64_t line, int64_t col) {
    OvoStr *text = ovo_read_file(path, line, col);
    OvoArray *lines = array_of_ptrs(0);
    int64_t start = 0;
    while (start < text->bytes) {
        const char *newline = memchr(text->data + start, '\n', (size_t)(text->bytes - start));
        int64_t end = newline == NULL ? text->bytes : (int64_t)(newline - text->data);
        int64_t stop = end;
        if (newline != NULL && stop > start && text->data[stop - 1] == '\r') {
            stop--;
        }
        array_append_ptr(lines, str_from_bytes(text->data + start, (size_t)(stop - start)));
        start = end + 1;
    }
    return lines;
}

int32_t ovo_file_exists(const OvoStr *path) {
    struct stat info;
    return stat(path->data, &info) == 0 && S_ISREG(info.st_mode);
}

void ovo_remove_file(const OvoStr *path, int64_t line, int64_t col) {
    if (unlink(path->data) != 0) {
        failf(line, col, "cannot remove file '%s': %s", path->data, os_error(errno));
    }
}

void *ovo_array_insert_slot(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                            int64_t col) {
    if (index < 0 || index > array->len) {
        failf(line, col, "insert index %" PRId64 " is out of bounds (length %" PRId64 ")", index,
              array->len);
    }
    ovo_array_push_slot(array, elem_size);
    char *at = array->data + elem_size * index;
    memmove(at + elem_size, at, (size_t)(elem_size * (array->len - 1 - index)));
    return at;
}

void ovo_array_remove(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                      int64_t col) {
    if (index < 0 || index >= array->len) {
        failf(line, col, "remove index %" PRId64 " is out of bounds (length %" PRId64 ")", index,
              array->len);
    }
    char *at = array->data + elem_size * index;
    memmove(at, at + elem_size, (size_t)(elem_size * (array->len - 1 - index)));
    array->len--;
}

OvoArray *ovo_array_slice(const OvoArray *array, int64_t start, int64_t end, int64_t elem_size,
                          int64_t line, int64_t col) {
    if (start < 0 || end < start || end > array->len) {
        failf(line, col,
              "slice range %" PRId64 "..%" PRId64 " is out of bounds (length %" PRId64 ")", start,
              end, array->len);
    }
    OvoArray *part = ovo_array_new(elem_size, end - start);
    if (end > start) {
        memcpy(part->data, array->data + elem_size * start, (size_t)(elem_size * (end - start)));
    }
    return part;
}

/* (run-process program args): PATH lookup, inherited stdio, returns the exit
 * status or 128 + signal number. */
int64_t ovo_run_process(const OvoStr *program, const OvoArray *args, int64_t line, int64_t col) {
    /* Rust's Command rejects interior NUL bytes before spawning. */
    int has_nul = memchr(program->data, '\0', (size_t)program->bytes) != NULL;
    OvoStr **items = (OvoStr **)args->data;
    for (int64_t i = 0; i < args->len && !has_nul; i++) {
        has_nul = memchr(items[i]->data, '\0', (size_t)items[i]->bytes) != NULL;
    }
    if (has_nul) {
        failf(line, col, "cannot run process '%s': nul byte found in provided data",
              program->data);
    }
    char **argv = ovo_alloc((int64_t)sizeof(char *) * (args->len + 2));
    argv[0] = (char *)program->data;
    for (int64_t i = 0; i < args->len; i++) {
        argv[i + 1] = (char *)items[i]->data;
    }
    argv[args->len + 1] = NULL;
    fflush(stdout);
    fflush(stderr);
    pid_t pid;
    int error = posix_spawnp(&pid, program->data, NULL, NULL, argv, environ);
    if (error != 0) {
        failf(line, col, "cannot run process '%s': %s", program->data, os_error(error));
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) {
            failf(line, col, "cannot run process '%s': %s", program->data, os_error(errno));
        }
    }
    if (WIFEXITED(status)) {
        return WEXITSTATUS(status);
    }
    if (WIFSIGNALED(status)) {
        return 128 + WTERMSIG(status);
    }
    return -1;
}

/* --- C types of external functions (src/typeck/ffi.ovo) ------------------- */

int64_t ovo_ffi_int(int64_t value, int64_t min, int64_t max, const OvoStr *type, int64_t line,
                    int64_t col) {
    if (value < min || value > max) {
        failf(line, col, "%" PRId64 " is out of range for C type %s (%" PRId64 "..%" PRId64 ")",
              value, type->data, min, max);
    }
    return value;
}

int64_t ovo_ffi_uint64(int64_t value, const OvoStr *type, int64_t line, int64_t col) {
    if (value < 0) {
        failf(line, col, "C function returned %" PRIu64 " (%s), which does not fit in int",
              (uint64_t)value, type->data);
    }
    return value;
}

const char *ovo_ffi_cstr(const OvoStr *s, int64_t line, int64_t col) {
    if (memchr(s->data, '\0', (size_t)s->bytes) != NULL) {
        fail("string passed to C contains a NUL character", line, col);
    }
    return s->data;
}

OvoStr *ovo_ffi_from_cstr(const char *p, int64_t line, int64_t col) {
    if (p == NULL) {
        fail("C function returned a null string", line, col);
    }
    size_t len = strlen(p);
    if (!valid_utf8((const unsigned char *)p, len)) {
        fail("C function returned a string that is not valid UTF-8", line, col);
    }
    return ovo_str_new(p, (int64_t)len);
}

void ovo_ffi_nonnull(const void *p, const OvoStr *type, int64_t line, int64_t col) {
    if (p == NULL) {
        failf(line, col, "null pointer: cannot access a field of C struct %s", type->data);
    }
}
