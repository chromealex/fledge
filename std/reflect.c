// Native helpers of std/reflect.fdg: the bits of floats.
#include <stdint.h>
#include <string.h>
uint64_t fdg_reflect_f64_bits(double x) { uint64_t b; memcpy(&b, &x, 8); return b; }
double fdg_reflect_f64_from(uint64_t b) { double x; memcpy(&x, &b, 8); return x; }
int64_t fdg_reflect_f32_bits(float x) { uint32_t b; memcpy(&b, &x, 4); return b; }
float fdg_reflect_f32_from(int64_t b) { uint32_t u = (uint32_t)b; float x; memcpy(&x, &u, 4); return x; }
