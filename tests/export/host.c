// C host of tests/export/geo.fdg: every type mapping, callbacks both ways, errors, memory rules and threads.
// tests/export.sh links it with libgeo.a and with the shared library, and compares the output with want.txt.
#include "geo.h"
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void show(const char *what, fl_str s) { printf("%s: %s (%lld, zero after: %d)\n", what, s.ptr, (long long)s.len, s.ptr[s.len] == 0); }

static int32_t twice(void *ctx, int32_t x) { *(int *)ctx += 1; return x * 2; }
static fl_str shout(void *ctx, fl_str s) {
    static char buf[64];
    (void)ctx;
    size_t n = (size_t)s.len;
    for (size_t i = 0; i < n && i < 63; i++) buf[i] = (char)(s.ptr[i] >= 'a' && s.ptr[i] <= 'z' ? s.ptr[i] - 32 : s.ptr[i]);
    buf[n < 63 ? n : 63] = 0;
    return fl_cstr(buf);
}
static void seen(void *ctx, Vec3 v, int32_t i) { (void)ctx; printf("each_vec %d: %g %g %g\n", i, v.x, v.y, v.z); }
static int64_t maxof(void *ctx, int64_t a, int64_t b) { (void)ctx; return a > b ? a : b; }
// a callback that calls the library again, from inside a call
static int32_t nested(void *ctx, int32_t x) {
    (void)ctx;
    fl_str g = greet(fl_cstr("inner"));
    return add(x, (int32_t)g.len);
}

static int errors_seen;
static void on_error(void *ctx, const char *json) { (void)ctx; errors_seen++; printf("handler: %s\n", json); }

#define THREADS 8
static void *worker(void *arg) {
    int id = (int)(intptr_t)arg, bad = 0;
    char name[32];
    for (int i = 0; i < 20000; i++) {
        snprintf(name, sizeof name, "t%d-%d", id, i);
        fl_str g = greet(fl_cstr(name));
        char want[64];
        snprintf(want, sizeof want, "hello, %s!", name);
        if (strcmp(g.ptr, want) != 0) bad++;
        fl_arr_int e = evens(i % 50);
        for (int k = 0; k < e.len; k++) if (e.ptr[k] != 2 * k) bad++;
        // the result of the last call can be given to the next one
        if (e.len > 3 && item(e, 3) != 6) bad++;
        if (i % 1000 == 0 && (item(e, 99) != 0 || geo_error() == NULL)) bad++;
        int calls = 0;
        fl_fn_int__int f = { twice, &calls };
        if (apply(f, i) != 4 * i || calls != 2) bad++;
        fl_fn_int__int a = adder(id);
        if (a.fn(a.ctx, i) != i + id) bad++;
    }
    if (churn(1000, id) != churn(1000, id)) bad++;
    geo_thread_end();
    return (void *)(intptr_t)bad;
}

int main(void) {
    geo_init();
    printf("add: %d\n", add(2, 40));
    printf("mul_long: %lld\n", (long long)mul_long(3000000000LL, 3));
    double x1 = mix(1, 0.5, 0.25f, false), x2 = mix(1, 0.5, 0.25f, true);
    printf("mix: %g %g\n", x1, x2);
    bool n1 = negate(true), n2 = negate(false);
    printf("negate: %d %d\n", n1, n2);
    int32_t s1 = sides(Shape_Ball), s2 = sides(Shape_Box), s3 = sides(Shape_Capsule);
    printf("sides: %d %d %d, next: %d\n", s1, s2, s3, next_shape(Shape_Capsule));
    Vec3 a = { 1, 2, 3 }, b = { 0.5f, 0.25f, 0.125f };
    Vec3 v = vadd(a, b);
    printf("vadd: %g %g %g\n", v.x, v.y, v.z);
    Vec3 ps[3] = { { 1, 1, 1 }, { 2, 2, 2 }, { 3, 4, 5 } };
    scale_all((fl_arr_Vec3){ ps, 3 }, 2.0f);
    printf("scale_all: %g %g %g / %g %g %g\n", ps[0].x, ps[1].y, ps[2].z, ps[2].x, ps[2].y, ps[2].z);
    double ds[4] = { 1.5, 2.5, -1, 4 };
    printf("sum_f64: %g\n", sum_f64((fl_arr_f64){ ds, 4 }));
    printf("sum_f64 empty: %g\n", sum_f64((fl_arr_f64){ NULL, 0 }));
    int32_t xs[5] = { 0 };
    fill((fl_arr_int){ xs, 5 }, 10);
    printf("fill: %d %d %d %d %d\n", xs[0], xs[1], xs[2], xs[3], xs[4]);
    fl_arr_int g = grown((fl_arr_int){ xs, 5 }, 3);
    printf("grown: len %lld:", (long long)g.len);
    for (int i = 0; i < g.len; i++) printf(" %d", g.ptr[i]);
    printf(" / C: %d %d %d\n", xs[0], xs[1], xs[4]);
    uint8_t bs[4] = { 200, 100, 50, 1 };
    printf("bytes_sum: %lld\n", (long long)bytes_sum((fl_arr_u8){ bs, 4 }));
    bool fs[5] = { true, false, true, true, false };
    printf("count_true: %d\n", count_true((fl_arr_bool){ fs, 5 }));
    Shape ss[3] = { Shape_Box, Shape_Capsule, Shape_Box };
    printf("shapes_sides: %d\n", shapes_sides((fl_arr_Shape){ ss, 3 }));

    show("greet", greet(fl_cstr("C")));
    fl_str part = { "world and more", 5 };
    show("greet part", greet(part));
    show("greet empty", greet((fl_str){ NULL, 0 }));
    fl_arr_str w = words(fl_cstr("one two  three"));
    printf("words: %lld:", (long long)w.len);
    for (int i = 0; i < w.len; i++) printf(" [%s]", w.ptr[i].ptr);
    printf("\n");
    fl_str parts[3] = { fl_cstr("a"), fl_cstr("b"), { "cdef", 2 } };
    show("join_all", join_all((fl_arr_str){ parts, 3 }, fl_cstr("+")));
    fl_arr_int e = evens(5);
    printf("evens: %d %d %d %d %d (%lld)\n", e.ptr[0], e.ptr[1], e.ptr[2], e.ptr[3], e.ptr[4], (long long)e.len);

    int32_t at = -1;
    int32_t st = find_word((fl_arr_str){ parts, 3 }, fl_cstr("b"), &at);
    printf("find_word b: %d %d\n", st, at);
    at = -1;
    st = find_word((fl_arr_str){ parts, 3 }, fl_cstr("z"), &at);
    printf("find_word z: %d %d error %s\n", st, at, geo_error() ? geo_error() : "none");
    printf("find_word no out: %d\n", find_word((fl_arr_str){ parts, 3 }, fl_cstr("a"), NULL));
    int32_t ten = 10;
    int32_t h1 = half_or(&ten, 7), h2 = half_or(NULL, 7);
    printf("half_or: %d %d\n", h1, h2);
    fl_str bob = fl_cstr("bob");
    show("name_or", name_or(&bob));
    show("name_or none", name_or(NULL));

    int32_t n = 0;
    st = parse_pos(fl_cstr("123"), &n);
    printf("parse_pos 123: %d %d error %s\n", st, n, geo_error() ? geo_error() : "none");
    st = parse_pos(fl_cstr("x1"), &n);
    printf("parse_pos x1: %d error %s code %d\n", st, geo_error(), geo_error_code());
    st = parse_pos(fl_cstr("-5"), &n);
    printf("parse_pos -5: %d error %s\n", st, geo_error());
    st = checked(21, &n);
    printf("checked 21: %d %d\n", st, n);
    st = checked(-1, &n);
    printf("checked -1: %d error %s code %d\n", st, geo_error(), geo_error_code());
    st = checked(5000, &n);
    printf("checked 5000: %d error %s code %d\n", st, geo_error(), geo_error_code());
    int32_t m4 = must_even(4), m3 = must_even(3); // C leaves the order of arguments open: one call per statement
    printf("must_even: %d %d\n", m4, m3);
    printf("must_even error: %s\n", geo_error());
    Vec3 neg = { 0, 0, 0 };
    double ds2[3] = { 1, -2.5, -3 };
    st = first_neg((fl_arr_f64){ ds2, 3 }, &neg);
    printf("first_neg: %d %g\n", st, neg.x);
    st = first_neg((fl_arr_f64){ ds2, 1 }, &neg);
    printf("first_neg none: %d\n", st);

    Body b1 = { .mass = 2.5, .pos = { 1, 2, 3 }, .id = 7, .alive = true, .shape = Shape_Box };
    Body b2 = { .mass = 1.5, .pos = { 4, 5, 6 }, .id = 8, .alive = false, .shape = Shape_Ball };
    Body h = heavier(b1, b2);
    printf("heavier: id %d mass %g pos %g %g %g alive %d shape %d\n", h.id, h.mass, h.pos.x, h.pos.y, h.pos.z, h.alive, h.shape);
    printf("total_mass: %g\n", total_mass((fl_arr_f64){ ds, 2 }, b2));

    int calls = 0;
    fl_fn_int__int tw = { twice, &calls };
    int32_t ap = apply(tw, 5);
    printf("apply: %d (calls %d)\n", ap, calls);
    show("apply_str", apply_str((fl_fn_str__str){ shout, NULL }, fl_cstr("loud")));
    each_vec((fl_fn_Vec3_int__void){ seen, NULL }, (fl_arr_Vec3){ ps, 2 });
    int64_t ls[4] = { 3, 9, -2, 7 };
    printf("reduce: %lld\n", (long long)reduce((fl_arr_long){ ls, 4 }, (fl_fn_long_long__long){ maxof, NULL }, -100));
    printf("nested: %d\n", apply((fl_fn_int__int){ nested, NULL }, 1));

    fl_fn_int__int add5 = adder(5);
    int32_t a1 = add5.fn(add5.ctx, 1), a10 = add5.fn(add5.ctx, 10);
    printf("adder: %d %d\n", a1, a10);
    fl_fn_str_f64__str tg = tagger(fl_cstr("t"));
    show("tagger", tg.fn(tg.ctx, fl_cstr("x"), 1.5));
    fl_fn_Vec3__Vec3 mv = mover(b);
    Vec3 moved = mv.fn(mv.ctx, a);
    printf("mover: %g %g %g\n", moved.x, moved.y, moved.z);
    // The counter keeps its array and map across calls on the host thread.
    fl_fn_void__long c = counter();
    geo_keep();
    for (int i = 0; i < 3; i++) greet(fl_cstr("between"));
    long long c1 = (long long)c.fn(c.ctx), c2 = (long long)c.fn(c.ctx);
    greet(fl_cstr("between"));
    long long c3 = (long long)c.fn(c.ctx);
    geo_keep();
    for (int i = 0; i < 3; i++) greet(fl_cstr("between"));
    if (c.fn(c.ctx) != 6) return 1;
    printf("counter: %lld %lld %lld\n", c1, c2, c3);

    printf("ptr_echo: %d\n", ptr_echo(&calls) == (void *)&calls);
    printf("sizes: %llu\n", (unsigned long long)sizes(18446744073709551615ULL, 2));
    printf("big_sum: %lld\n", (long long)big_sum(1000000));
    say(fl_cstr("hi"));
    fflush(stdout);

    // runtime errors: the call gives zero, geo_error() the JSON, and the handler sees it
    geo_on_error(on_error, NULL);
    int32_t three[3] = { 1, 2, 3 };
    int32_t it = item((fl_arr_int){ three, 3 }, 1);
    printf("item: %d error %s\n", it, geo_error() ? geo_error() : "none");
    printf("item 7: %d\n", item((fl_arr_int){ three, 3 }, 7));
    printf("item 7 error: %s\n", geo_error());
    printf("checked_item: %d\n", checked_item((fl_arr_int){ three, 3 }, -1, &n));
    st = checked_item((fl_arr_int){ three, 3 }, 9, &n);
    printf("checked_item 9: %d %s\n", st, geo_error());
    it = add(1, 1);
    printf("add after errors: %d error %s\n", it, geo_error() ? geo_error() : "none");
    printf("overflow: %d\n", add(2147483647, 1));
    quit(3);
    printf("quit: %s\n", geo_error());
    printf("handler calls: %d\n", errors_seen);
    geo_on_error(NULL, NULL);

    // many calls on one thread: each frees what the one before made
    long long total = 0;
    for (int i = 0; i < 200000; i++) total += greet(fl_cstr("loop")).len + words(fl_cstr("a b c")).len;
    printf("loop: %lld\n", total);

    pthread_t ts[THREADS];
    for (int i = 0; i < THREADS; i++) pthread_create(&ts[i], NULL, worker, (void *)(intptr_t)i);
    int bad = 0;
    for (int i = 0; i < THREADS; i++) {
        void *r;
        pthread_join(ts[i], &r);
        bad += (int)(intptr_t)r;
    }
    printf("threads: %d bad\n", bad);
    geo_thread_end();
    printf("after thread_end: %d\n", add(1, 2));
    return 0;
}
