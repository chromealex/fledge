// Where errors of embedded programs are, with several files and several programs (tests/embed.sh).
#include <stdio.h>
#include "fledge.h"

static fledge_program *one; // of one file

static void call(const char *what, fledge_program *p, const char *f) {
    fledge_value r;
    char *e = 0;
    fledge_call(p, f, 0, 0, &r, &e);
    printf("%s: %s\n", what, e ? e : "no error");
    fledge_free_error(e);
}
static fledge_value host(void *user, const fledge_value *args, int32_t n) {
    call("one file", one, "past");
    fledge_value none = {0};
    return none;
}

int main(void) {
    char *e = 0;
    one = fledge_compile("fn past() -> int {\n\tlet xs = [1]\n\treturn xs[len(xs)]\n}\n", &e);
    if (!one) return printf("%s\n", e), 1;
    for (int jit = 0; jit < 2; jit++) {
        printf("%s\n", jit ? "machine code" : "the interpreter");
        fledge_context *c = fledge_context_new();
        if (fledge_allow(c, "all", &e) || fledge_context_jit(c, jit) || fledge_context_host(c, "fn host()", host, 0)) return 1;
        fledge_program *p = fledge_context_compile(c,
            "use other\n"
            "use json\n"
            "fn far() -> int {\n"
            "\treturn other.small(7)\n"
            "}\n"
            "fn near() -> int {\n"
            "\tlet xs = [1]\n"
            "\treturn xs[len(xs)]\n"
            "}\n"
            "fn nested() -> int {\n"
            "\thost()\n"
            "\treturn other.small(8)\n"
            "}\n", &e);
        if (!p) return printf("%s\n", e), 1;
        call("other file", p, "far");
        call("main file", p, "near");
        call("other file, after a call from the host", p, "nested");
        fledge_free(p);
        fledge_context_free(c);
    }
    fledge_free(one);
    return 0;
}
