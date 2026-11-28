/* Unicode property tables for the ovo runtime (internal).
 *
 * The data lives in ovo_unicode_data.c, generated from the Rust toolchain's
 * own char/str behavior by tests/runtime_unicode.rs, so the runtime agrees
 * with the reference interpreter by construction. Regenerate with
 * `OVO_BLESS=1 cargo test --test runtime_unicode`.
 */

#ifndef OVO_UNICODE_H
#define OVO_UNICODE_H

#include <stddef.h>
#include <stdint.h>

/* Inclusive code point range. Tables are sorted and non-overlapping. */
typedef struct {
    uint32_t lo;
    uint32_t hi;
} OvoRange;

/* A code point whose case mapping is not itself; sorted by `from`. */
typedef struct {
    uint32_t from;
    uint32_t to[3];
    uint32_t len;
} OvoCaseMap;

/* char::is_whitespace */
extern const OvoRange ovo_whitespace_ranges[];
extern const size_t ovo_whitespace_count;

/* Characters `{:?}` on a str writes as \u{...} */
extern const OvoRange ovo_escape_ranges[];
extern const size_t ovo_escape_count;

/* Case_Ignorable, for the final-sigma rule of str::to_lowercase */
extern const OvoRange ovo_case_ignorable_ranges[];
extern const size_t ovo_case_ignorable_count;

/* Cased and not Case_Ignorable (only that combination affects the rule) */
extern const OvoRange ovo_cased_ranges[];
extern const size_t ovo_cased_count;

/* char::to_uppercase / char::to_lowercase */
extern const OvoCaseMap ovo_upper_map[];
extern const size_t ovo_upper_count;
extern const OvoCaseMap ovo_lower_map[];
extern const size_t ovo_lower_count;

/* Unicode version the tables were generated from, e.g. "18.0.0". */
extern const char ovo_unicode_version[];

#endif
