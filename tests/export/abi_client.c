/* Compiled twice, with the independent v1 declarations and with today's generated ones.
 * The former object is linked unchanged to the static library and then to the shared one. */
#include <geo.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

#define LAYOUT(t, s, a) _Static_assert(sizeof(t) == (s) && _Alignof(t) == (a), #t " size or alignment")
#define FIELD(t, f, n) _Static_assert(offsetof(t, f) == (n), #t "." #f)
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "ABI client line %d: %s\n", __LINE__, #x); return 1; } } while (0)
_Static_assert(FLEDGE_GEO_ABI_VERSION == 1u, "expected the v1 ABI");
_Static_assert(Shape_Capsule == 2, "enum order");
LAYOUT(Shape, 1, 1);
LAYOUT(Vec3, 12, 4);
FIELD(Vec3, x, 0); FIELD(Vec3, y, 4); FIELD(Vec3, z, 8);
LAYOUT(Body, 32, 8);
FIELD(Body, mass, 0); FIELD(Body, pos, 8); FIELD(Body, id, 20);
FIELD(Body, alive, 24); FIELD(Body, shape, 25);
LAYOUT(fl_str, 16, 8);
FIELD(fl_str, ptr, 0); FIELD(fl_str, len, 8);
LAYOUT(fl_arr_Vec3, 16, 8);
FIELD(fl_arr_Vec3, ptr, 0); FIELD(fl_arr_Vec3, len, 8);
LAYOUT(fl_fn_int__int, 16, 8);
FIELD(fl_fn_int__int, fn, 0); FIELD(fl_fn_int__int, ctx, 8);

/* A layout test alone would accept a signature change that C converts implicitly. */
#define TYPE(symbol, signature) _Static_assert(_Generic(&(symbol), signature: 1, default: 0), #symbol " type")
TYPE(geo_abi_version, uint32_t (*)(void));
TYPE(geo_error, const char *(*)(void));
TYPE(geo_error_code, int32_t (*)(void));
TYPE(geo_keep, void (*)(void));
TYPE(geo_thread_end, void (*)(void));
TYPE(add, int32_t (*)(int32_t, int32_t));
TYPE(mul_long, int64_t (*)(int64_t, int64_t));
TYPE(mix, double (*)(uint64_t, double, float, bool));
TYPE(greet, fl_str (*)(fl_str));
TYPE(heavier, Body (*)(Body, Body));
TYPE(scale_all, void (*)(fl_arr_Vec3, float));
TYPE(parse_pos, int32_t (*)(fl_str, int32_t *));
TYPE(item, int32_t (*)(fl_arr_int, int32_t));
TYPE(apply, int32_t (*)(fl_fn_int__int, int32_t));
TYPE(adder, fl_fn_int__int (*)(int32_t));

static int32_t inc(void *ctx, int32_t value) {
    *(int32_t *)ctx += value;
    return value + 1;
}

int main(void) {
    CHECK(geo_abi_version() == FLEDGE_GEO_ABI_VERSION);
    CHECK(add(20, 22) == 42 && mul_long(3000000000LL, 2) == 6000000000LL);
    CHECK(mix(1, 2.5, 1.0f, true) == -4.5);
    fl_str text = greet((fl_str){ "ABI", 3 });
    geo_keep();
    Body b = { 4, { 1, 2, 3 }, 17, true, Shape_Capsule };
    Body h = heavier(b, b);
    CHECK(h.mass == 4.5 && h.pos.y == 2 && h.id == 17 && h.alive && h.shape == Shape_Capsule);
    Vec3 p = { 1, 2, 3 };
    scale_all((fl_arr_Vec3){ &p, 1 }, 0.5f);
    CHECK(p.x == 0.5f && p.y == 1 && p.z == 1.5f);
    int32_t n = 0;
    CHECK(apply((fl_fn_int__int){ inc, &n }, 10) == 12 && n == 21);
    fl_fn_int__int f = adder(40);
    CHECK(f.fn(f.ctx, 2) == 42);
    CHECK(parse_pos((fl_str){ "17", 2 }, &n) == 0 && n == 17);
    CHECK(parse_pos((fl_str){ "oops", 4 }, &n) == 1);
    CHECK(geo_abi_version() == FLEDGE_GEO_ABI_VERSION); /* preserves the last error */
    CHECK(geo_error() && strstr(geo_error(), "oops") && geo_error_code() == -1);
    item((fl_arr_int){ NULL, 0 }, 0);
    CHECK(geo_error() && strstr(geo_error(), "FDG1001"));
    CHECK(text.len == 11 && !memcmp(text.ptr, "hello, ABI!", 11));
    geo_thread_end();
    return 0;
}
