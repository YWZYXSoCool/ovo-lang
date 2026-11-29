/* ovo runtime library (libovort) interface. */

#ifndef OVORT_H
#define OVORT_H

#include <stddef.h>
#include <stdint.h>

/* Large enough for any formatted double: the longest is a subnormal like
 * "-0.000...0002225073858507201" (sign, "0.", 323 zeros, 17 digits) or
 * "-1797...000" (sign plus 309 digits). */
#define OVO_F64_BUF 400

/* Writes `value` as the reference interpreter displays a float, NUL
 * terminated, and returns the length (excluding the NUL). `out` must hold
 * at least OVO_F64_BUF bytes. */
size_t ovo_format_f64(double value, char *out);

/* Growable byte buffer. Zero-initialize before first use. */
typedef struct {
    char *data;
    size_t len;
    size_t cap;
} OvoBuf;

void ovo_buf_reserve(OvoBuf *buf, size_t extra);
void ovo_buf_push(OvoBuf *buf, const char *bytes, size_t len);

/* String operations on valid UTF-8, matching the interpreter's builtins.
 * Results are appended to `out`. */
void ovo_utf8_upper(const char *s, size_t len, OvoBuf *out);              /* upper */
void ovo_utf8_lower(const char *s, size_t len, OvoBuf *out);              /* lower */
void ovo_utf8_trim(const char *s, size_t len, size_t *start, size_t *trimmed_len); /* trim */
int ovo_utf8_all_whitespace(const char *s, size_t len);                   /* whitespace? */
/* A string nested in an array, struct or enum display: Rust's `{:?}`. */
void ovo_utf8_debug_quote(const char *s, size_t len, OvoBuf *out);
int ovo_char_is_whitespace(uint32_t c);

/* --- values shared with generated code ------------------------------------
 *
 * int -> i64, float -> double, bool -> i1 (one byte in memory),
 * Unit -> i8 0 when stored (functions returning Unit return void),
 * string -> OvoStr*, (array T) -> OvoArray*, struct -> pointer to its fields,
 * enum -> pointer to { i32 tag, payload... }.
 */

typedef struct {
    int64_t bytes; /* UTF-8 length */
    int64_t chars; /* code points, so `len` is O(1) */
    char data[];   /* NUL terminated for convenience; not counted */
} OvoStr;

typedef struct {
    int64_t len;
    int64_t cap;
    char *data; /* len elements of the element type's size */
} OvoArray;

void *ovo_alloc(int64_t size);

/* Call stack: the caller pushes the callee's frame with the call site. */
void ovo_push_frame(const char *function, int64_t line, int64_t col);
void ovo_pop_frame(void);

/* Runtime errors report `line`:`col` (line 0: no location) and exit 1. */
_Noreturn void ovo_panic(const char *message, int64_t line, int64_t col);
_Noreturn void ovo_overflow(int64_t line, int64_t col);
_Noreturn void ovo_exit(int64_t status, int64_t line, int64_t col);

int64_t ovo_div_i64(int64_t a, int64_t b, int64_t line, int64_t col);
int64_t ovo_rem_i64(int64_t a, int64_t b, int64_t line, int64_t col);
double ovo_rem_f64(double a, double b);

OvoStr *ovo_str_new(const char *bytes, int64_t len);
OvoStr *ovo_str_concat(const OvoStr *a, const OvoStr *b);
OvoStr *ovo_str_join_parts(int64_t count, OvoStr *const *parts);
int32_t ovo_str_cmp(const OvoStr *a, const OvoStr *b);
int32_t ovo_str_eq(const OvoStr *a, const OvoStr *b);

OvoStr *ovo_show_int(int64_t value);
OvoStr *ovo_show_float(double value);
OvoStr *ovo_show_bool(int32_t value);
OvoStr *ovo_show_unit(void);
OvoStr *ovo_show_nested_str(const OvoStr *value);

OvoArray *ovo_array_new(int64_t elem_size, int64_t count);
void *ovo_array_push_slot(OvoArray *array, int64_t elem_size);
void *ovo_array_slot(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                     int64_t col);

void ovo_print(const OvoStr *template, int64_t count, OvoStr *const *args, int32_t newline,
               int32_t to_stderr, int64_t line, int64_t col);

/* Builtins. Functions taking `line`/`col` can fail with the interpreter's
 * runtime error for that builtin. Predicates return 0 or 1. */
int64_t ovo_abs_i64(int64_t value, int64_t line, int64_t col);
OvoStr *ovo_str_upper(const OvoStr *s);
OvoStr *ovo_str_lower(const OvoStr *s);
OvoStr *ovo_str_trim(const OvoStr *s);
int32_t ovo_str_all_whitespace(const OvoStr *s);
int32_t ovo_str_contains(const OvoStr *s, const OvoStr *needle);
int32_t ovo_str_starts_with(const OvoStr *s, const OvoStr *prefix);
int32_t ovo_str_ends_with(const OvoStr *s, const OvoStr *suffix);
OvoArray *ovo_str_split(const OvoStr *s, const OvoStr *separator, int64_t line, int64_t col);
OvoStr *ovo_str_join(const OvoArray *items, const OvoStr *separator);
OvoStr *ovo_str_replace(const OvoStr *s, const OvoStr *from, const OvoStr *to, int64_t line,
                        int64_t col);
OvoArray *ovo_str_chars(const OvoStr *s);
OvoArray *ovo_str_bytes(const OvoStr *s);
int64_t ovo_str_ord(const OvoStr *s, int64_t line, int64_t col);
OvoStr *ovo_chr(int64_t code, int64_t line, int64_t col);
int64_t ovo_parse_int(const OvoStr *s, int64_t line, int64_t col);
double ovo_parse_float(const OvoStr *s, int64_t line, int64_t col);
int64_t ovo_to_int(double value, int64_t line, int64_t col);
OvoStr *ovo_read_file(const OvoStr *path, int64_t line, int64_t col);

/* C types of external functions: range checks and string conversions. */
int64_t ovo_ffi_int(int64_t value, int64_t min, int64_t max, const OvoStr *type, int64_t line,
                    int64_t col);
int64_t ovo_ffi_uint64(int64_t value, const OvoStr *type, int64_t line, int64_t col);
const char *ovo_ffi_cstr(const OvoStr *s, int64_t line, int64_t col);
OvoStr *ovo_ffi_from_cstr(const char *p, int64_t line, int64_t col);
void ovo_ffi_nonnull(const void *p, const OvoStr *type, int64_t line, int64_t col);
void ovo_write_file(const OvoStr *path, const OvoStr *text, int64_t line, int64_t col);
void ovo_append_file(const OvoStr *path, const OvoStr *text, int64_t line, int64_t col);
OvoArray *ovo_read_lines(const OvoStr *path, int64_t line, int64_t col);
int32_t ovo_file_exists(const OvoStr *path);
void ovo_remove_file(const OvoStr *path, int64_t line, int64_t col);
void *ovo_array_insert_slot(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                            int64_t col);
void ovo_array_remove(OvoArray *array, int64_t index, int64_t elem_size, int64_t line,
                      int64_t col);
OvoArray *ovo_array_slice(const OvoArray *array, int64_t start, int64_t end, int64_t elem_size,
                          int64_t line, int64_t col);

int64_t ovo_run_process(const OvoStr *program, const OvoArray *args, int64_t line,
                        int64_t col);

#endif
