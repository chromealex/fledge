#include "lib.h"
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifndef _WIN32
#include <sys/resource.h>
#endif

typedef struct { fl_memory *m; fl_fn_int_int__long f; } Store;
static int errors;
static void on_error(void *ctx, const char *json) { (void)ctx; errors++; (void)json; }
static int32_t twice(void *ctx, int32_t n) { (void)ctx; return 2 * n; }

static Store make(int32_t (*ask)(void *, int32_t), void *ctx, int64_t bytes) {
    Store s;
    s.m = lib_memory_new(bytes);
    fl_memory *before = lib_memory_use(s.m);
    s.f = store_open((fl_fn_int__int){ ask, ctx });
    lib_memory_use(before);
    return s;
}
static int64_t on(const Store *s, int what, int n) {
    fl_memory *before = lib_memory_use(s->m);
    int64_t r = s->f.fn(s->f.ctx, what, n);
    lib_memory_use(before);
    return r;
}
// leaves its store for another one and comes back, and asks whether the first can be freed now
static int32_t refused;
static int32_t frees(void *ctx, int32_t n) {
    const Store *s = ctx;
    fl_memory *before = lib_memory_use(NULL);
    refused += !lib_memory_free(before);
    on(s, 0, n);
    refused += !lib_memory_free(before);
    lib_memory_use(before);
    return 1;
}
static int64_t fill(const Store *s, int from) {
    for (int i = 0; i < 400; i++) {
        on(s, 0, from + i);
        on(s, 1, 40);
    }
    return on(s, 3, 0);
}
// asks another store in the middle of a call of the first one
static int32_t other(void *ctx, int32_t n) {
    const Store *s = ctx;
    on(s, 0, n);
    char text[32];
    snprintf(text, sizeof text, "%s", store_text(n).ptr);
    return (int32_t)(on(s, 1, n) % 1000) + (int32_t)strlen(text);
}
static void *there(void *p) {
    Store *s = p;
    static int64_t r;
    r = fill(s, 1000);
    lib_memory_free(s->m); // made on another thread
    lib_thread_end();
    return &r;
}
static void *enter(void *p) {
    if (lib_memory_use(p) != NULL) errors += 100;
    if (!lib_error()) errors += 100; // the other thread uses it
    lib_thread_end();
    return NULL;
}
static void *busy(void *p) {
    (void)p;
    int64_t *bad = p;
    for (int i = 0; i < 200; i++) {
        Store a = make(twice, NULL, 0), b = make(other, &a, 5000);
        int64_t x = fill(&a, i), y = fill(&b, i);
        *bad += x != y || on(&b, 2, 5) == 0;
        lib_memory_free(b.m);
        lib_memory_free(a.m);
    }
    lib_thread_end();
    return NULL;
}

// arrays in function values, both ways: those of the object are read in place
static int64_t answer[2];
static fl_arr_long look(void *ctx, fl_arr_Spot spots, fl_arr_u8 bytes) {
    answer[0] = spots.len * 100 + bytes.len;
    answer[1] = spots.ptr[spots.len - 1].n + *(int *)ctx;
    return (fl_arr_long){ answer, 2 };
}
static void arrays(void) {
    int more = 1000;
    fl_memory *m = lib_memory_new(0), *before = lib_memory_use(m);
    fl_fn_arr_Spot_int__arr_Spot f = rows_open((fl_fn_arr_Spot_arr_u8__arr_long){ look, &more });
    Spot in[3] = { { 0.5, 1 }, { 1.5, 2 }, { 2.5, 3 } };
    f.fn(f.ctx, (fl_arr_Spot){ in, 3 }, 10);
    fl_arr_Spot out = f.fn(f.ctx, (fl_arr_Spot){ in, 2 }, 20);
    store_text(1), store_text(2), store_text(3); // the object still has them
    printf("arrays %d %d %g %d\n", (int)out.len, out.ptr[0].n, out.ptr[4].x, out.ptr[4].n);
    lib_memory_use(before);
    lib_memory_free(m);
}

int main(int argc, char **argv) {
    (void)argv;
    lib_on_error(on_error, NULL);
    if (argc > 1) { // of a debug library: what comes after the end of a memory is found
        Store s = make(twice, NULL, 0);
        fill(&s, 0);
        lib_memory_free(s.m);
        errors = 0;
        int64_t r = s.f.fn(s.f.ctx, 3, 0);
        printf("call %lld, %d, %s\n", (long long)r, errors, lib_error() && strstr(lib_error(), "lib_memory_free() has freed") ? "found" : "not found");
        fl_memory *before = lib_memory_use(s.m);
        printf("use %d, %d\n", before == NULL, errors);
        int freed = lib_memory_free(s.m);
        printf("free %d, %d\n", freed, errors);
        return 0;
    }
    // the same work gives the same in a memory of its own, with other calls in between, as in the first one
    Store a = make(twice, NULL, 0), b = make(twice, NULL, 100000);
    int64_t want = fill(&a, 7);
    for (int i = 0; i < 400; i++) {
        on(&b, 0, 7 + i);
        fl_str t = store_text(i);
        on(&b, 1, 40);
        if (atoi(t.ptr + 5) != i || store_half(2 * i) != i) printf("wrong text\n");
        if (i % 50 == 0) lib_thread_end(); // of the thread, not of the stores
    }
    printf("same %d\n", on(&b, 3, 0) == want);
    arrays();
    // a store that asks another one, and an error in the middle
    Store c = make(other, &a, 0);
    fill(&c, 7);
    int64_t before = on(&c, 5, 0);
    printf("asked %lld\n", (long long)(on(&c, 2, 10) - before));
    errors = 0;
    printf("error %lld", (long long)on(&c, 4, 99999));
    printf(" %d, then %lld\n", errors, (long long)on(&c, 4, 3));
    Store g = make(frees, &a, 0);
    fill(&g, 0);
    on(&g, 2, 1);
    printf("refused %d", refused);
    printf(", freed after it %d\n", lib_memory_free(g.m));
    // in use: neither freed nor used by another thread, and lib_thread_end does nothing to it
    errors = 0;
    lib_memory_use(c.m);
    int in_use = lib_memory_free(c.m);
    lib_thread_end();
    pthread_t t;
    pthread_create(&t, NULL, enter, c.m);
    pthread_join(t, NULL);
    lib_memory_use(NULL);
    printf("free in use %d, %d errors, still %lld\n", in_use, errors, (long long)on(&c, 4, 3));
    // from here to another thread, which uses and frees it
    void *r;
    Store d = make(twice, NULL, 0);
    fill(&d, 0);
    pthread_create(&t, NULL, there, &d);
    pthread_join(t, &r);
    Store e = make(twice, NULL, 0);
    fill(&e, 0);
    printf("moved %d\n", *(int64_t *)r == fill(&e, 1000));
    printf("freed %d %d %d %d\n", lib_memory_free(a.m), lib_memory_free(b.m), lib_memory_free(c.m), lib_memory_free(e.m));
    // many come and go on four threads, and nothing stays
    int64_t bad[4] = { 0 };
    pthread_t ts[4];
    for (int i = 0; i < 4; i++) pthread_create(&ts[i], NULL, busy, &bad[i]);
    for (int i = 0; i < 4; i++) pthread_join(ts[i], NULL);
    printf("bad %d\n", (int)(bad[0] + bad[1] + bad[2] + bad[3]));
    Store f = make(twice, NULL, 0);
    long first = 0, last = 0;
    for (int i = 0; i < 200000; i++) {
        on(&f, 0, i);
        on(&f, 1, 1000); // 800 MB of temporary data
#ifndef _WIN32
        if (i == 20000 || i == 199999) {
            struct rusage u;
            getrusage(RUSAGE_SELF, &u);
            first = first ? first : u.ru_maxrss;
            last = u.ru_maxrss;
        }
#endif
    }
#ifdef __APPLE__
    first /= 1024, last /= 1024;
#endif
    lib_memory_free(f.m);
    if (last - first > 100000) printf("grew by %ld KB\n", last - first);
    lib_thread_end();
    return 0;
}
