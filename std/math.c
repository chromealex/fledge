// Native part of the module math: math.sin and math.cos of one value in one function, through one call of the
// system that gives both (src/inline.rs, `sincos`). Every mode calls these, so all give the same bits; on macOS
// they may differ from sin and cos alone in the last bit (spec/modules/math.md).
#include <math.h>
// fdg: inline
#ifdef __APPLE__
// const: a release build computes it once for the sin and the cos of one value
extern struct __double2 __sincos_stret(double) __attribute__((const));
extern struct __float2 __sincosf_stret(float) __attribute__((const));
double fdg_math_sin2(double x) { return __sincos_stret(x).__sinval; }
double fdg_math_cos2(double x) { return __sincos_stret(x).__cosval; }
float fdg_math_sin2f(float x) { return __sincosf_stret(x).__sinval; }
float fdg_math_cos2f(float x) { return __sincosf_stret(x).__cosval; }
#else
double fdg_math_sin2(double x) { return sin(x); }
double fdg_math_cos2(double x) { return cos(x); }
float fdg_math_sin2f(float x) { return sinf(x); }
float fdg_math_cos2f(float x) { return cosf(x); }
#endif
