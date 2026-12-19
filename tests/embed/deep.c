// Deep recursion in an embedded program is FDG1009, in the interpreter and as machine code (argument 1), on the main
// thread, on one with a small stack, through the host and in a coroutine; the next call works.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "fledge.h"
#ifdef _WIN32
#include <windows.h>
#else
#include <pthread.h>
#endif
static const char *src =
    "fn down(n: int) -> int {\n\tif n == 0 {\n\t\treturn 0\n\t}\n\treturn down(n - 1) + n % 7\n}\n"
    "fn odd(n: int) -> int {\n\tif n == 0 {\n\t\treturn 0\n\t}\n\treturn even(n - 1) + 1\n}\n"
    "fn even(n: int) -> int {\n\tif n == 0 {\n\t\treturn 1\n\t}\n\treturn odd(n - 1) * 3 % 1000\n}\n"
    "fn bounce(n: int) -> int {\n\treturn again(n) + 1\n}\n";
static fledge_program *p;
static int bad, levels, caught;

static int call(const char *f, int n, int *out) { // 0, or 9 for FDG1009
    char *err = 0;
    fledge_value a = fledge_int(n), r;
    int st = fledge_call(p, f, &a, 1, &r, &err);
    if (st == 0) { if (out) *out = (int)r.i; return 0; }
    int deep = err && strstr(err, "FDG1009");
    if (!deep) { printf("FAIL %s: %s\n", f, err ? err : "no error"); bad = 1; }
    fledge_free_error(err);
    return deep ? 9 : 1;
}
static fledge_value again(void *ctx, const fledge_value *args, int32_t n) {
    (void)ctx; (void)n;
    levels++;
    int r = 0;
    if (call("bounce", (int)args[0].i - 1, &r) == 9) caught++;
    return fledge_int(r);
}
static void all(const char *where) {
    static const char *const fs[] = { "down", "down", "even", "bounce" };
    for (int i = 0; i < 4; i++) {
        int r = 0;
        levels = caught = 0;
        int st = call(fs[i], 2000000000, 0);
        if (i < 3 ? st != 9 : !caught || levels < 20) { printf("FAIL %s: %s gave %d (%d levels, %d caught)\n", where, fs[i], st, levels, caught); bad = 1; }
        if (call("down", 100, &r) || r != 297) { printf("FAIL %s: the call after %s\n", where, fs[i]); bad = 1; }
    }
}
#ifdef _WIN32
static DWORD WINAPI small(LPVOID x) { all("small thread"); (void)x; return 0; }
static void on_small(void) { HANDLE t = CreateThread(0, 512 << 10, small, 0, STACK_SIZE_PARAM_IS_A_RESERVATION, 0); WaitForSingleObject(t, INFINITE); }
#else
static void *small(void *x) { all("small thread"); return x; }
static void on_small(void) {
    pthread_t t;
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setstacksize(&a, 512 << 10);
    pthread_create(&t, &a, small, 0);
    pthread_join(t, 0);
}
#endif
int main(int argc, char **argv) {
    char *err = 0;
    fledge_context *c = fledge_context_new();
    if (argc > 1 && argv[1][0] == '1' && fledge_context_jit(c, 1)) { printf("no machine code\n"); return 2; }
    fledge_context_host(c, "fn again(n: int) -> int", again, 0);
    p = fledge_context_compile(c, src, &err);
    if (!p) { printf("FAIL %s\n", err); return 1; }
    all("main thread");
    on_small();
    fledge_value a = fledge_int(2000000000), r;
    for (int i = 0; i < 3; i++) {
        fledge_co *co = fledge_co_new(p, "down", &a, 1, &err);
        int st = co ? fledge_co_resume(co, fledge_none(), &r, &err) : -1;
        if (st != 101 || !strstr(err, "FDG1009")) { printf("FAIL coroutine: %d\n", st); bad = 1; }
        fledge_co_free(co);
    }
    all("after the coroutines");
    fledge_set_stack(p, 100 << 20); // more than the thread has
    on_small();
    printf(bad ? "bad\n" : "ok\n");
    return bad;
}
