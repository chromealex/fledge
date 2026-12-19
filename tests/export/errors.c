// Many runtime errors in calls of geo.fdg (tests/export_langs.sh): 1000 in a row, on 8 threads at once, with floating
// point values and the rounding mode held across them, and one in a callback inside a call. On Windows the test also builds
// it with Control Flow Guard and, where the processor has them, shadow stacks: both watch the jump out of a failed call.
#include <fenv.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#define IMPORT __declspec(dllimport)
#else
#include <pthread.h>
#define IMPORT
#endif

typedef struct { const int32_t *ptr; int64_t len; } ints;
typedef struct { int32_t (*fn)(void *, int32_t); void *ctx; } fn_int;
IMPORT int32_t add(int32_t a, int32_t b);
IMPORT int32_t item(ints xs, int32_t i);
IMPORT int32_t apply(fn_int f, int32_t x);
IMPORT const char *geo_error(void);
IMPORT void geo_thread_end(void);

static int failed(void) {
    const char *e = geo_error();
    return e && strstr(e, "\"FDG1001\"");
}

// 1000 errors; a, b, c, d live in saved registers when the host is optimised
static int many(double seed) {
    ints none = {0, 0};
    double a = seed, b = seed * 2, c = seed * 3, d = seed * 4;
    volatile double a2 = a, b2 = b, c2 = c, d2 = d;
    int errors = 0;
    for (int i = 0; i < 1000; i++) {
        item(none, i);
        errors += failed() != 0;
        a = a * 0.75 + 1.5; b = b * 0.5 + 2.5; c = c * 0.25 + 3.5; d = d * 0.125 + 4.5;
        a2 = a2 * 0.75 + 1.5; b2 = b2 * 0.5 + 2.5; c2 = c2 * 0.25 + 3.5; d2 = d2 * 0.125 + 4.5;
    }
    return a == a2 && b == b2 && c == c2 && d == d2 && add(1, 2) == 3 ? errors : -1;
}

static int results[8];
#ifdef _WIN32
static DWORD WINAPI thread(void *p) {
#else
static void *thread(void *p) {
#endif
    int n = (int)(intptr_t)p;
    results[n] = many(n + 0.1);
    geo_thread_end();
    return 0;
}

static int inner = 0;
static int32_t callback(void *ctx, int32_t x) {
    ints none = {0, 0};
    item(none, 5); // fails inside a call of the library that goes on afterwards
    inner += failed() != 0;
    return x + *(int32_t *)ctx;
}

int main(void) {
#ifdef _WIN32
    DWORD guard = 0, shadow = 0;
    GetProcessMitigationPolicy(GetCurrentProcess(), (PROCESS_MITIGATION_POLICY)7, &guard, sizeof guard);
    GetProcessMitigationPolicy(GetCurrentProcess(), (PROCESS_MITIGATION_POLICY)15, &shadow, sizeof shadow);
    fprintf(stderr, "Control Flow Guard %s, shadow stack %s\n", guard & 1 ? "on" : "off", shadow & 1 ? "on" : "off");
#endif
    printf("in a row: %d\n", many(0.1));
    fesetround(FE_UPWARD);
    printf("rounding up: %d %d\n", many(0.3), fegetround() == FE_UPWARD);
    fesetround(FE_TONEAREST);
#ifdef _WIN32
    HANDLE ids[8];
    for (int i = 0; i < 8; i++) ids[i] = CreateThread(0, 0, thread, (void *)(intptr_t)i, 0, 0);
    for (int i = 0; i < 8; i++) WaitForSingleObject(ids[i], INFINITE);
#else
    pthread_t ids[8];
    for (int i = 0; i < 8; i++) pthread_create(&ids[i], 0, thread, (void *)(intptr_t)i);
    for (int i = 0; i < 8; i++) pthread_join(ids[i], 0);
#endif
    int sum = 0;
    for (int i = 0; i < 8; i++) sum += results[i];
    printf("threads: %d\n", sum);
    int32_t step = 10;
    int32_t r = apply((fn_int){callback, &step}, 1);
    printf("callback: %d %d\n", r, inner);
    geo_thread_end();
}
