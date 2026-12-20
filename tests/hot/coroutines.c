// A host calls a second program. Its caller and callee both wait across reloads.
#include "fledge.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "check failed at %d: %s\n", __LINE__, #x); exit(1); } } while (0)
static fledge_program *inner;
static fledge_value pause_event(void *u, const fledge_value *args, int n) {
    (void)u;
    CHECK(n == 1);
    return fledge_yield(args[0]);
}
static fledge_value bridge(void *u, const fledge_value *args, int n) {
    (void)u;
    fledge_value res;
    if (fledge_call(inner, "process", args, n, &res, NULL)) return fledge_error("inner call stopped");
    return res;
}
static const char outer_code[] =
    "fn task(x: int) -> int {\n\tlet label = \"outer\"\n\tlet v = bridge(x)\n\treturn 95 + len(label) + v + outer_step()\n}\n"
    "fn outer_step() -> int {\n\treturn 1\n}\n";
static const char inner_code[] =
    "fn process(x: int) -> int {\n\tlet v = pause_event(x)\n\treturn 10 + v + inner_step()\n}\n"
    "fn inner_step() -> int {\n\treturn 2\n}\n";
static void edit(fledge_program *outer, int frame) {
    char src[512];
    snprintf(src, sizeof src, "fn task(x: int) -> int {\n\treturn 200 + bridge(x) + outer_step()\n}\n"
        "fn outer_step() -> int {\n\treturn %d\n}\n", frame);
    CHECK(fledge_reload(outer, src, NULL) == 0);
    snprintf(src, sizeof src, "fn process(x: int) -> int {\n\treturn 20 + x + inner_step()\n}\n"
        "fn inner_step() -> int {\n\treturn %d\n}\n", 2*frame);
    CHECK(fledge_reload(inner, src, NULL) == 0);
}
int main(void) {
    CHECK(fledge_host("fn pause_event(x: int) -> int", pause_event, NULL) == 0);
    CHECK(fledge_host("fn bridge(x: int) -> int", bridge, NULL) == 0);
    fledge_program *outer = fledge_compile(outer_code, NULL);
    inner = fledge_compile(inner_code, NULL);
    CHECK(inner && outer);
    CHECK(fledge_reload(outer, outer_code, NULL) == 0);
    CHECK(fledge_reload(inner, inner_code, NULL) == 0);
    fledge_co *co[2];
    fledge_value v, arg;
    for (int i = 0; i < 2; i++) {
        arg = fledge_int(i+5);
        co[i] = fledge_co_new(outer, "task", &arg, 1, NULL);
        CHECK(co[i]);
        CHECK(fledge_co_resume(co[i], fledge_none(), &v, NULL) == 2 && v.i == i+5);
    }
    for (int i = 1; i < 16; ++i) edit(outer, i);
    fledge_co_free(co[1]);
    for (int i = 16; i <= 32; ++i) edit(outer, i);
    CHECK(fledge_reload(inner, "fn process( {", NULL) == 1);
    CHECK(fledge_co_resume(co[0], fledge_int(7), &v, NULL) == 0);
    CHECK(v.i == 100 + 10 + 7 + 32 + 64);
    fledge_co_free(co[0]);
    edit(outer, 33);
    arg = fledge_int(9);
    CHECK(fledge_call(outer, "task", &arg, 1, &v, NULL) == 0);
    CHECK(v.i == 200 + 20 + 9 + 33 + 66);
    fledge_free(outer);
    fledge_free(inner);

    // Keep a borrowed result across a reload and an owned one across program destruction.
    fledge_program *titles = fledge_compile("fn title() -> str { return \"before\" }", NULL);
    CHECK(titles);
    CHECK(fledge_call(titles, "title", NULL, 0, &v, NULL) == 0);
    CHECK(fledge_reload(titles, "fn title() -> str { return \"after\" }", NULL) == 0);
    CHECK(v.kind == FLEDGE_STR && v.len == 6 && !memcmp(v.s, "before", 6));
    CHECK(fledge_call_owned(titles, "title", NULL, 0, &v, NULL) == 0);
    fledge_free(titles);
    CHECK(v.kind == FLEDGE_STR && v.len == 5 && !memcmp(v.s, "after", 5));
    fledge_free_string(v.s, v.len);
    puts("cross-program reload: ok");
    return 0;
}
