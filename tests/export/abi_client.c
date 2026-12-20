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
_Static_assert(Shape_Ball == 0 && Shape_Box == 1 && Shape_Capsule == 2, "enum order");
LAYOUT(Shape, 1, 1);
LAYOUT(Vec3, 12, 4);
FIELD(Vec3, x, 0); FIELD(Vec3, y, 4); FIELD(Vec3, z, 8);
LAYOUT(Body, 32, 8);
FIELD(Body, mass, 0); FIELD(Body, pos, 8); FIELD(Body, id, 20);
FIELD(Body, alive, 24); FIELD(Body, shape, 25);
/* The pointer type matters too, including constness and the callback ABI. */
#define MEMBER(t, f, ty) _Static_assert(_Generic(((t *)0)->f, ty: 1, default: 0), #t "." #f " type")
#define SLICE(t, element) \
    LAYOUT(t, 16, 8); FIELD(t, ptr, 0); FIELD(t, len, 8); \
    MEMBER(t, ptr, element *); MEMBER(t, len, int64_t)
SLICE(fl_str, const char);
SLICE(fl_arr_str, fl_str);
SLICE(fl_arr_int, int32_t);
SLICE(fl_arr_long, int64_t);
SLICE(fl_arr_bool, bool);
SLICE(fl_arr_u8, uint8_t);
SLICE(fl_arr_f64, double);
SLICE(fl_arr_Shape, Shape);
SLICE(fl_arr_Vec3, Vec3);

#define CALLBACK(t, result, ...) \
    LAYOUT(t, 16, 8); FIELD(t, fn, 0); FIELD(t, ctx, 8); \
    MEMBER(t, ctx, void *); MEMBER(t, fn, result (*)(__VA_ARGS__))
CALLBACK(fl_fn_int__int, int32_t, void *, int32_t);
CALLBACK(fl_fn_str__str, fl_str, void *, fl_str);
CALLBACK(fl_fn_Vec3_int__void, void, void *, Vec3, int32_t);
CALLBACK(fl_fn_long_long__long, int64_t, void *, int64_t, int64_t);
CALLBACK(fl_fn_str_f64__str, fl_str, void *, fl_str, double);
CALLBACK(fl_fn_void__long, int64_t, void *);
CALLBACK(fl_fn_Vec3__Vec3, Vec3, void *, Vec3);

#define ABI(result, name, ...) _Static_assert(_Generic(&(name), result (*)(__VA_ARGS__): 1, default: 0), #name " type");
#include "abi-v1/exports.inc"
#undef ABI

static void on_error(void *ctx, const char *json) {
    if (json && strstr(json, "FDG1001")) ++*(int *)ctx;
}

static void visit(void *ctx, Vec3 v, int32_t i) {
    if (i == 0) *(Vec3 *)ctx = v;
}

static fl_str identity(void *ctx, fl_str s) {
    *(int64_t *)ctx = s.len;
    return s;
}

static int32_t inc(void *ctx, int32_t value) {
    *(int32_t *)ctx += value;
    return value + 1;
}

int main(void) {
    CHECK(geo_abi_version() == FLEDGE_GEO_ABI_VERSION);
    geo_init();
    int errors = 0;
    geo_on_error(on_error, &errors);
    CHECK(ptr_echo(&errors) == &errors && ptr_echo(NULL) == NULL);
    CHECK(next_shape(Shape_Capsule) == Shape_Ball && sides(Shape_Box) == 6);
    CHECK(!negate(true) && sizes(UINT64_MAX - 1, 1) == UINT64_MAX);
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
    Vec3 moved = { 0, 0, 0 };
    each_vec((fl_fn_Vec3_int__void){ visit, &moved }, (fl_arr_Vec3){ &p, 1 });
    CHECK(moved.x == p.x && moved.y == p.y && moved.z == p.z);
    fl_fn_Vec3__Vec3 move = mover(p);
    geo_keep();
    int64_t seen = 0;
    fl_str binary = apply_str((fl_fn_str__str){ identity, &seen }, (fl_str){ "a\0b", 3 });
    CHECK(seen == 3 && binary.len == 5 && !memcmp(binary.ptr, "[a\0b]", 6));
    int32_t n = 12;
    CHECK(half_or(NULL, 17) == 17 && half_or(&n, 17) == 6);
    fl_str parts[] = { { "a", 1 }, { "b", 1 } };
    CHECK(find_word((fl_arr_str){ parts, 2 }, parts[1], &n) == 0 && n == 1);
    CHECK(find_word((fl_arr_str){ parts, 1 }, parts[1], &n) == 1 && n == 1 && !geo_error());
    CHECK(checked(-1, &n) == 1 && geo_error_code() == 1 && n == 1);
    CHECK(checked(1001, &n) == 1 && geo_error_code() == 0);
    n = 0;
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
    CHECK(errors == 1);
    moved = move.fn(move.ctx, p);
    CHECK(moved.x == 1 && moved.y == 2 && moved.z == 3);
    geo_on_error(NULL, NULL);
    geo_thread_end();
    return 0;
}
