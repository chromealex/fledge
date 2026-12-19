// fledge_set_profiling (spec/profile.md): prints the folded stacks of two calls, and checks the rest of the API.
#include "fledge.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *src =
    "fn add(n: int) -> long {\n\tvar s = long(0)\n\tfor i in 0..n {\n\t\ts += long(i%7)\n\t}\n\treturn s\n}\n"
    "fn key(n: int) -> long {\n\treturn add(n)\n}\n"
    "fn sorted(n: int) -> int {\n\tvar v = [3, 1, 2]\n\tsort_by(v, x => key(n+x))\n\treturn v[0]\n}\n"
    "fn work(n: int) -> long {\n\treturn add(n)+long(sorted(n/8))\n}\n";
static int bad;
static void check(int ok, const char *what) { if (!ok) { printf("FAIL %s\n", what); bad = 1; } }
static void call(fledge_program *p, const char *f, int64_t n) {
    fledge_value a = fledge_int(n), r;
    char *err = 0;
    if (fledge_call(p, f, &a, 1, &r, &err)) { printf("FAIL %s: %s\n", f, err); bad = 1; }
}
int main(void) {
    char *err = 0, small[4] = "abc";
    fledge_program *p = fledge_compile(src, &err);
    if (!p) { printf("FAIL %s\n", err); return 1; }
    check(fledge_profile_folded(p, 0, 0) == 0, "a profile before any");
    call(p, "work", 1000000);
    check(fledge_profile_folded(p, 0, 0) == 0, "a profile while off");
    check(fledge_set_profiling(p, 1) == 0, "turn it on");
    call(p, "work", 20000000);
    call(p, "add", 5000000);
    check(fledge_set_profiling(p, 0) == 0, "turn it off");
    size_t n = fledge_profile_folded(p, 0, 0);
    call(p, "work", 20000000);
    check(n > 1 && fledge_profile_folded(p, 0, 0) == n, "calls while off change nothing");
    check(fledge_profile_folded(p, small, sizeof small) == n && !strcmp(small, "abc"), "no partial copy");
    char *t = malloc(n);
    check(fledge_profile_folded(p, t, n) == n && strlen(t) == n - 1, "the copy");
    fputs(t, stdout);
    size_t m = fledge_profile_speedscope(p, 0, 0);
    char *j = malloc(m);
    fledge_profile_speedscope(p, j, m);
    check(m > 1 && strstr(j, "speedscope.app/file-format-schema.json") && strstr(j, "{\"name\":\"work\"}"), "speedscope");
    fledge_set_profiling(p, 1);
    check(fledge_profile_folded(p, 0, 0) == 0, "on starts with an empty profile");
    fledge_free(p); // while on
    fledge_context *c = fledge_context_new();
    if (fledge_context_jit(c, 1) == 0) {
        p = fledge_context_compile(c, src, &err);
        check(p && fledge_set_profiling(p, 1) == 1, "machine code has no profile");
        fledge_free(p);
    }
    fledge_context_free(c);
    free(t), free(j);
    if (!bad) puts("ok");
    return bad;
}
