#include <stdbool.h>
#include <stdint.h>
#include <string.h>

int8_t negate8(int8_t n) { return (int8_t)-n; }
uint16_t double16(uint16_t n) { return (uint16_t)(n * 2); }
uint64_t big(void) { return UINT64_C(1) << 40; }
unsigned char last_byte(const char *s) { size_t n = strlen(s); return n ? (unsigned char)s[n - 1] : 0; }
bool is_odd(int n) { return n % 2 != 0; }
const char *greeting(void) { return "héllo from C"; }
float half(float x) { return x / 2; }
