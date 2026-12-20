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

// a function of the source and one of a module with the same name: the host calls its own, also when a reload adds it
// after the other, and when the module goes
#define MODULE "use math\nfn go() -> int {\n\tif math.is_nan(0.5) {\n\t\treturn 0\n\t}\n\treturn 1\n}\n"
#define OWN "fn is_nan(a: int) -> int {\n\treturn a + 2\n}\n"
// two closures of one function have one name: one that did not change keeps its place, the other takes a new one;
// a test needs none
#define PICK "fn pick(k: int) -> int {\n\tlet fs: [fn(int) -> int] = [x => x + 1%03d, x => x + %d]\n\tlet f = fs[k]\n\treturn f(k)\n}\ntest \"t\" {\n\tassert(pick(0) > 0)\n}\n"

static void call(const char *what, const char *fn, fledge_value a, int n) {
    fledge_value r;
    char *err = NULL;
    if (fledge_call(prog, fn, &a, n, &r, &err) != 0) {
        printf("%s: %s\n", what, err);
        fledge_free_error(err);
    } else {
        printf("%s: %lld\n", what, (long long)r.i);
    }
}

static void reload(const char *what, const char *src) {
    char *err = NULL;
    int r = fledge_reload(prog, src, &err);
    printf("%s: %d%s%s\n", what, r, err ? " " : "", err ? err : "");
    fledge_free_error(err);
}

// An old caller can start its loop after a reload changed how the setter uses the field.
#define ROW_RUN \
    "struct Row {\n\tx: [int]\n}\n" \
    "fn run(n: int) -> int {\n\ttick(12345)\n\tlet r = Row { x: [1] }\n" \
    "\tfor i in 0..n {\n\t\tput(r, [1])\n\t}\n\treturn r.x[0]\n}\n"
#define SET_ROW ROW_RUN "fn put(r: Row, v: [int]) {\n\tr.x = v\n}\n"
#define ADD_ROW ROW_RUN "fn put(r: Row, v: [int]) {\n\tv[0] = r.x[0] + v[0]\n\tr.x = v\n}\n"

// Reload while a coroutine is waiting inside two calls. The old callers return
// through their original code, but the next call of step must see the latest edit.
#define PAUSE "fn task() -> int {\n\treturn inner() + 100\n}\n" \
    "fn inner() -> int {\n\ttick(9876)\n\treturn step() + 10\n}\n" \
    "fn step() -> int {\n\treturn 1\n}\n"
#define EDIT "fn task() -> int {\n\treturn inner() + 200\n}\n" \
    "fn inner() -> int {\n\treturn step() + 20\n}\n" \
    "fn step() -> int {\n\treturn %d\n}\n"

static int waiting(void) {
    char src[512], *err = NULL;
    fledge_value result;
    prog = fledge_compile(PAUSE, &err);
    if (!prog || fledge_reload(prog, PAUSE, &err)) return 1;
    fledge_co *co = fledge_co_new(prog, "task", NULL, 0, &err);
    if (!co || fledge_co_resume(co, fledge_none(), &result, &err) != 2 || result.i != 9876) return 1;
    for (int i = 2; i <= 32; ++i) {
        snprintf(src, sizeof src, EDIT, i);
        if (fledge_reload(prog, src, &err)) return 1;
    }
    if (fledge_co_resume(co, fledge_none(), &result, &err) || result.i != 142) return 1;
    fledge_co_free(co);
    if (fledge_reload(prog, src, &err)) return 1;
    if (fledge_call(prog, "task", NULL, 0, &result, &err) || result.i != 252) return 1;
    fledge_free(prog);
    return 0;
}

static fledge_value tick(void *user, const fledge_value *args, int32_t n) {
    switch (args[0].i) {
    case 2: reload("bad", BAD); break;
    case 3: reload("types", TYPES); break;
    case 4: reload("header", HEADER); break;
    case 5: reload("keeps", KEEPS); break;
    case 6: reload("v2", V2); break;
    case 9876: fledge_yield(args[0]); break;
    case 12345: reload("replace setter", ADD_ROW); break;
    }
    return fledge_int(0);
}

int main(void) {
    fledge_host("fn tick(i: int)", tick, NULL);
    char *err = NULL;
    if (waiting()) {
        puts("failed to resume across reloads");
        return 1;
    }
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

    prog = fledge_compile(SET_ROW, &err);
    if (!prog) {
        printf("compile setter: %s\n", err);
        return 1;
    }
    call("after setter change", "run", fledge_int(4000), 1);
    fledge_free(prog);

    prog = fledge_compile(MODULE, &err);
    call("module only", "go", fledge_int(0), 0);
    reload("own is_nan", MODULE OWN);
    call("own is_nan", "is_nan", fledge_int(40), 1);
    reload("no module", OWN);
    call("still own", "is_nan", fledge_int(40), 1);
    reload("no is_nan", "fn go() -> int {\n\treturn 1\n}\n");
    call("gone", "is_nan", fledge_int(40), 1);
    fledge_free(prog);

    char src[1000];
    snprintf(src, sizeof src, PICK, 0, 7);
    prog = fledge_compile(src, &err);
    int n = 0;
    for (;; n++) {
        snprintf(src, sizeof src, PICK, 0, n < 2000 ? 7 : n - 1990);
        if (fledge_reload(prog, src, &err) != 0) {
            break;
        }
        fledge_value a, b;
        if (fledge_call(prog, "pick", (fledge_value[]){fledge_int(0)}, 1, &a, NULL) || fledge_call(prog, "pick", (fledge_value[]){fledge_int(1)}, 1, &b, NULL) ||
            a.i != 1000 || b.i != (n < 2000 ? 8 : n - 1989)) {
            printf("reload %d: pick gives %lld and %lld\n", n, (long long)a.i, (long long)b.i);
            break;
        }
    }
    printf("reloads: %d, then %s\n", n, err);
    fledge_free_error(err);
    call("runs on", "pick", fledge_int(1), 1);
    fledge_free(prog);
    return 0;
}
