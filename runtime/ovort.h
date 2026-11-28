/* ovo runtime library (libovort) interface. */

#ifndef OVORT_H
#define OVORT_H

#include <stddef.h>

/* Large enough for any formatted double: the longest is a subnormal like
 * "-0.000...0002225073858507201" (sign, "0.", 323 zeros, 17 digits) or
 * "-1797...000" (sign plus 309 digits). */
#define OVO_F64_BUF 400

/* Writes `value` as the reference interpreter displays a float, NUL
 * terminated, and returns the length (excluding the NUL). `out` must hold
 * at least OVO_F64_BUF bytes. */
size_t ovo_format_f64(double value, char *out);

#endif
