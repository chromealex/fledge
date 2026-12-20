// C++ client's view of the 1.0 C ABI. Keep these declarations independent of the header generator.
// Only the declarations used by host.cpp belong here.
#pragma once
#include <stdint.h>

struct Vec3 { float x, y, z; };
using Shape = uint8_t;
constexpr Shape Shape_Capsule = 2;
struct Body { double mass; Vec3 pos; int32_t id; bool alive; Shape shape; };
struct fl_str { const char *ptr; int64_t len; };
struct fl_arr_Vec3 { Vec3 *ptr; int64_t len; };
struct fl_arr_int { int32_t *ptr; int64_t len; };
struct fl_fn_int__int { int32_t (*fn)(void *, int32_t); void *ctx; };

inline fl_str fl_cstr(const char *s) { return {s, -1}; }

extern "C" {
    uint32_t geo_abi_version(void);
    int32_t add(int32_t, int32_t);
    int64_t mul_long(int64_t, int64_t);
    double mix(uint64_t, double, float, bool);
    fl_str greet(fl_str);
    Body heavier(Body, Body);
    void scale_all(fl_arr_Vec3, float);
    int32_t parse_pos(fl_str, int32_t *);
    const char *geo_error(void);
    int32_t item(fl_arr_int, int32_t);
    int32_t apply(fl_fn_int__int, int32_t);
    fl_fn_int__int adder(int32_t);
    fl_arr_int evens(int32_t);
    void geo_keep(void);
    void geo_thread_end(void);
}
