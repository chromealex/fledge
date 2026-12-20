/* Portable checks of context isolation, interruption and reload. The
 * larger limits tests also need pthreads and getrusage. */
#include "fledge.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static char *error;
#define CHECK(q) do { if (!(q)) { \
    fprintf(stderr, "contexts.c:%d: %s: %s\n", __LINE__, #q, error ? error : "failed"); \
    exit(1); \
} } while (0)

typedef struct {
    fledge_program *program;
    fledge_program *stop;
    int id;
} Host;

static fledge_value value(void *user, const fledge_value *args, int32_t n) {
    Host *h = user;
    (void)args;
    CHECK(n == 0);
    if (h->stop) fledge_interrupt(h->stop);
    return fledge_int(h->id);
}

#define SOURCE(extra) \
    "fn run() -> int {\n" \
    "    var x = value()\n" \
    "    for i in 0..100000 {\n" \
    "        x += 1\n" \
    "    }\n" \
    "    return x+" extra "\n" \
    "}\n"

static const char forbidden[] =
    "allow ffi\n"
    "extern fn abs(i: int) -> int\n"
    "fn run() -> int {\n    return abs(-1)\n}\n";

static void expected(const char *text) {
    CHECK(error && strstr(error, text));
    fledge_free_error(error);
    error = NULL;
}

static void setup(Host *h, int jit) {
    fledge_context *cx = fledge_context_new();
    CHECK(cx && !fledge_context_jit(cx, jit));
    CHECK(!fledge_context_host(cx, "fn value() -> int", value, h));
    CHECK(!fledge_context_compile(cx, forbidden, &error));
    expected("FDG0018");
    h->program = fledge_context_compile(cx, SOURCE("0"), &error);
    CHECK(h->program && fledge_is_jit(h->program) == jit);
    /* Future grants and the lifetime of cx must not affect this program. */
    CHECK(!fledge_allow(cx, "ffi", &error));
    fledge_context_free(cx);
    fledge_set_interruptible(h->program, 1);
}

static void run(Host *h, int extra) {
    fledge_value result;
    CHECK(!fledge_call(h->program, "run", NULL, 0, &result, &error));
    CHECK(result.kind == FLEDGE_INT && result.i == h->id + 100000 + extra);
}

static void exercise(int jit) {
    Host a = {NULL, NULL, 3}, b = {NULL, NULL, 91};
    setup(&a, jit);
    setup(&b, jit);
    run(&a, 0);
    run(&b, 0);
    CHECK(fledge_reload(a.program, forbidden, &error) == 1);
    expected("FDG0018");
    run(&a, 0);
    if (jit) {
        CHECK(fledge_reload(a.program, SOURCE("7"), &error) == 2);
        expected("\"restart\"");
    } else {
        CHECK(!fledge_reload(a.program, SOURCE("7"), &error));
    }
    int extra = jit ? 0 : 7;
    /* Interrupt from the callback. The loop spans multiple interpreter
     * fuel slices and finishes even when the stop flag is lost. */
    a.stop = b.program;
    run(&a, extra);
    run(&b, 0);
    a.stop = a.program;
    CHECK(fledge_call(a.program, "run", NULL, 0, NULL, &error) == 101);
    expected("FDG1026");
    a.stop = NULL;
    run(&a, extra);
    fledge_free(a.program);
    run(&b, 0);
    fledge_free(b.program);
}

int main(void) {
    exercise(0);
    exercise(1);
    puts("embedded contexts ok");
    return 0;
}
