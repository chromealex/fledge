// tests/hot.sh: fledge_reload while a call runs, from a host function.
#include <stdio.h>
#include <string.h>
#include "fledge.h"

static fledge_program *prog;

#define V1 \
    "struct P {\n\tx: int\n}\n" \
    "fn step(t: int) -> int {\n\treturn t + 1\n}\n" \
    "fn keep(xs: [int], v: int) -> int {\n\treturn v\n}\n" \
    "fn run(n: int) -> int {\n\tvar total = 0\n\tlet p = P { x: 0 }\n\tlet xs: [int] = []\n" \
    "\tfor i in 0..n {\n\t\ttotal = step(total)\n\t\tp.x += keep(xs, 1)\n\t\ttick(i)\n\t}\n\treturn total * 1000 + p.x\n}\n"
// step adds 100 now; a new function; run itself changes too, but the running call keeps its code
#define V2 \
    "struct P {\n\tx: int\n}\n" \
    "fn step(t: int) -> int {\n\treturn t + twice(50)\n}\n" \
    "fn twice(v: int) -> int {\n\treturn v * 2\n}\n" \
    "fn keep(xs: [int], v: int) -> int {\n\treturn v\n}\n" \
    "fn run(n: int) -> int {\n\tvar total = 0\n\tlet p = P { x: 0 }\n\tlet xs: [int] = []\n" \
    "\tfor i in 0..n {\n\t\ttotal = step(total)\n\t\tp.x += keep(xs, 2)\n\t\ttick(i)\n\t}\n\treturn total * 1000 + p.x\n}\n"
#define BAD "fn step(t: int) -> int {\n\treturn t +\n}\n"
#define TYPES "struct P {\n\tx: int\n\ty: int\n}\nfn run(n: int) -> int {\n\treturn n\n}\n"
#define RUN \
    "fn run(n: int) -> int {\n\tvar total = 0\n\tlet p = P { x: 0 }\n\tlet xs: [int] = []\n" \
    "\tfor i in 0..n {\n\t\ttotal = step(total)\n\t\tp.x += keep(xs, 1)\n\t\ttick(i)\n\t}\n\treturn total * 1000 + p.x\n}\n"
#define HEADER "struct P {\n\tx: int\n}\nfn step(t: long) -> int {\n\treturn 1\n}\nfn keep(xs: [int], v: int) -> int {\n\treturn v\n}\n" RUN
// keep stores into an array of its caller now: the loop of the running `run` must not free each round
#define KEEPS "struct P {\n\tx: int\n}\nfn step(t: int) -> int {\n\treturn t + 1\n}\nfn keep(xs: [int], v: int) -> int {\n\tpush(xs, v)\n\treturn v\n}\n" RUN

static void reload(const char *what, const char *src) {
    char *err = NULL;
    int r = fledge_reload(prog, src, &err);
    printf("%s: %d%s%s\n", what, r, err ? " " : "", err ? err : "");
    fledge_free_error(err);
}

static fledge_value tick(void *user, const fledge_value *args, int32_t n) {
    switch (args[0].i) {
    case 2: reload("bad", BAD); break;
    case 3: reload("types", TYPES); break;
    case 4: reload("header", HEADER); break;
    case 5: reload("keeps", KEEPS); break;
    case 6: reload("v2", V2); break;
    }
    return fledge_int(0);
}

int main(void) {
    fledge_host("fn tick(i: int)", tick, NULL);
    char *err = NULL;
    prog = fledge_compile(V1, &err);
    if (!prog) {
        printf("compile: %s\n", err);
        return 1;
    }
    fledge_value r;
    // rounds 0-6 add 1 (the reload comes after the step of round 6), rounds 7-9 add 100; the old `run` adds keep(xs, 1)
    if (fledge_call(prog, "run", (fledge_value[]){fledge_int(10)}, 1, &r, &err) != 0) {
        printf("run: %s\n", err);
        return 1;
    }
    printf("run: %lld\n", (long long)r.i);
    fledge_call(prog, "twice", (fledge_value[]){fledge_int(21)}, 1, &r, &err);
    printf("twice: %lld\n", (long long)r.i);
    fledge_call(prog, "run", (fledge_value[]){fledge_int(2)}, 1, &r, &err);
    printf("run again: %lld\n", (long long)r.i);
    fledge_free(prog);
    return 0;
}
