/* Reads one 64-bit pattern per line (hex) and prints the formatted double. */

#include "../ovort.h"

#include <stdint.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    char line[64];
    char out[OVO_F64_BUF];
    while (fgets(line, sizeof line, stdin) != NULL) {
        unsigned long long bits = 0;
        if (sscanf(line, "%llx", &bits) != 1) {
            continue;
        }
        double value;
        uint64_t raw = (uint64_t)bits;
        memcpy(&value, &raw, sizeof value);
        ovo_format_f64(value, out);
        puts(out);
    }
    return 0;
}
