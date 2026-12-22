// C functions that return structs by value, one for each way the platforms return them (src/cret.rs).
#include <stdbool.h>
#include <stdint.h>

typedef struct { int32_t quot, rem; } Div;
typedef struct { uint64_t loc, len; } Range;
typedef struct { double w, h; } Size;
typedef struct { double x, y; } Point;
typedef struct { Point origin; Size size; } Rect;
typedef struct { double d; int64_t n; } DoubleLong;
typedef struct { int64_t n; double d; } LongDouble;
typedef struct { uint64_t a, b, c; } Three;
typedef struct { float x, y; } F2;
typedef struct { float x, y, z; } F3;
typedef struct { int8_t a; bool ok; uint16_t b; int32_t c; } Small;
typedef struct { void *p; int64_t n; } Handle;
typedef struct { int64_t a, b, c, d, e, f; } Six;
typedef struct { float f; int32_t i; } FloatInt;

Div div2(int32_t a, int32_t b) { return (Div){a / b, a % b}; }
Range range_of(uint64_t loc, uint64_t len) { return (Range){loc, len}; }
Size size_of(double w, double h) { return (Size){w, h}; }
Rect rect_of(double x, double y, double w, double h) { return (Rect){{x, y}, {w, h}}; }
DoubleLong dl(double d, int64_t n) { return (DoubleLong){d, n}; }
LongDouble ld(int64_t n, double d) { return (LongDouble){n, d}; }
Three three(uint64_t a) { return (Three){a, a + 1, UINT64_MAX}; }
F2 f2(float x) { return (F2){x, -x}; }
F3 f3(float x) { return (F3){x, x * 2, x * 3}; }
Small small(int8_t a) { return (Small){a, a < 0, 65535, -7}; }
Handle handle(int64_t n) { return (Handle){(void *)0, n}; }
Six six(int64_t a, double k, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    return (Six){a, b, c, d, e, f * (int64_t)k};
}
FloatInt float_int(float f, int32_t i) { return (FloatInt){f, i}; }
