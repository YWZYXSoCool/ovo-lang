/* Float display for the ovo runtime.
 *
 * Reproduces Rust's `impl Display for f64` (what the reference interpreter
 * prints): the shortest decimal digit string that parses back to the same
 * double, choosing the one closest to the exact value among equally short
 * candidates, written in plain positional notation with no exponent and no
 * trailing ".0" ("1", "0.1", "1000000000000000000000", "-0", "NaN", "inf").
 */

#include "ovort.h"

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* A decimal candidate `mantissa * 10^exp10` with no trailing zeros. */
typedef struct {
    uint64_t mantissa;
    int exp10;
} Decimal;

static void normalize(Decimal *d) {
    while (d->mantissa != 0 && d->mantissa % 10 == 0) {
        d->mantissa /= 10;
        d->exp10 += 1;
    }
}

static int round_trips(Decimal d, double x) {
    char text[64];
    snprintf(text, sizeof text, "%llue%d", (unsigned long long)d.mantissa, d.exp10);
    return strtod(text, NULL) == x;
}

/* The correctly rounded `digits`-digit decimal nearest to positive `x`. */
static Decimal nearest(double x, int digits) {
    char text[64];
    snprintf(text, sizeof text, "%.*e", digits - 1, x);
    /* text is "D.DDDDe[+-]XX" or "De[+-]XX" */
    uint64_t mantissa = 0;
    const char *p = text;
    for (; *p != 'e'; p++) {
        if (*p >= '0' && *p <= '9') {
            mantissa = mantissa * 10 + (uint64_t)(*p - '0');
        }
    }
    int exponent = atoi(p + 1);
    Decimal d = {mantissa, exponent - (digits - 1)};
    return d;
}

/* Whether positive `x` lies exactly halfway between two `digits`-digit
 * decimals. A double's exact decimal expansion has at most 767 significant
 * digits, so printing 800 shows all of it. */
static int halfway_at(double x, int digits, int extra) {
    char text[900];
    snprintf(text, sizeof text, "%.*e", digits - 1 + extra, x);
    int seen = 0;
    for (const char *p = text; *p != 'e'; p++) {
        if (*p < '0' || *p > '9') {
            continue;
        }
        if (seen == digits) {
            if (*p != '5') {
                return 0;
            }
        } else if (seen > digits && *p != '0') {
            return 0;
        }
        seen++;
    }
    return 1;
}

static int halfway(double x, int digits) {
    /* A short expansion settles almost every value; a non-tie that looks
     * like one there (rounding up from ...4999) is caught by the full one. */
    return halfway_at(x, digits, 20) && halfway_at(x, digits, 800);
}

/* Shortest round-tripping digits of positive, finite, non-zero `x`. */
static Decimal shortest(double x) {
    for (int digits = 1; digits <= 17; digits++) {
        Decimal c = nearest(x, digits);
        if (round_trips(c, x)) {
            /* printf breaks ties to even; Rust's shortest formatting takes
             * the larger candidate. */
            if (halfway(x, digits)) {
                Decimal truncated = nearest(x, digits + 1);
                truncated.mantissa /= 10;
                truncated.exp10 += 1;
                Decimal up = {truncated.mantissa + 1, truncated.exp10};
                if (round_trips(up, x)) {
                    c = up;
                }
            }
            normalize(&c);
            return c;
        }
        /* At powers of two the round-trip interval is asymmetric, so a
         * neighbour of the nearest candidate can round-trip when the nearest
         * one does not. At most one neighbour can. */
        Decimal up = {c.mantissa + 1, c.exp10};
        if (round_trips(up, x)) {
            normalize(&up);
            return up;
        }
        if (c.mantissa > 1) {
            Decimal down = {c.mantissa - 1, c.exp10};
            if (round_trips(down, x)) {
                normalize(&down);
                return down;
            }
        }
    }
    /* 17 significant digits always round-trip. */
    Decimal c = nearest(x, 17);
    normalize(&c);
    return c;
}

size_t ovo_format_f64(double value, char *out) {
    char *p = out;
    if (isnan(value)) {
        memcpy(out, "NaN", 4);
        return 3;
    }
    if (signbit(value)) {
        *p++ = '-';
        value = -value;
    }
    if (isinf(value)) {
        memcpy(p, "inf", 4);
        return (size_t)(p - out) + 3;
    }
    if (value == 0.0) {
        *p++ = '0';
        *p = '\0';
        return (size_t)(p - out);
    }

    Decimal d = shortest(value);
    char digits[24];
    int count = snprintf(digits, sizeof digits, "%llu", (unsigned long long)d.mantissa);
    /* value = 0.digits * 10^point */
    int point = d.exp10 + count;
    if (point <= 0) {
        *p++ = '0';
        *p++ = '.';
        for (int i = 0; i < -point; i++) {
            *p++ = '0';
        }
        memcpy(p, digits, (size_t)count);
        p += count;
    } else if (point < count) {
        memcpy(p, digits, (size_t)point);
        p += point;
        *p++ = '.';
        memcpy(p, digits + point, (size_t)(count - point));
        p += count - point;
    } else {
        memcpy(p, digits, (size_t)count);
        p += count;
        for (int i = 0; i < point - count; i++) {
            *p++ = '0';
        }
    }
    *p = '\0';
    return (size_t)(p - out);
}
