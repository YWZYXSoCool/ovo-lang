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

#endif
