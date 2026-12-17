/* A C program that runs Fledge code: tests/embed.sh builds and runs it. */
#include <stdio.h>
#include <string.h>
#include "fledge.h"

static const char *SOURCE =
    "fn score(word: str) -> int {\n"
    "    var s = 0\n"
    "    for c in word {\n"
    "        s += bonus(c)\n"
    "    }\n"
    "    return s\n"
    "}\n"
    "\n"
    "fn shout(s: str, times: int) -> str {\n"
    "    var out = \"\"\n"
    "    for i in 0..times {\n"
    "        out += upper(s) + \"!\"\n"
    "    }\n"
    "    return out\n"
    "}\n"
    "\n"
    "fn mean(a: float, b: float) -> float {\n"
    "    return (a + b) / 2.0\n"
    "}\n"
    "\n"
    "fn even(n: long) -> bool {\n"
    "    return n % 2 == 0\n"
    "}\n"
    "\n"
    "fn item(i: int) -> int {\n"
    "    let xs = [10, 20, 30]\n"
    "    return xs[i]\n"
    "}\n"
    "\n"
    "fn deep(n: int) -> int {\n"
    "    if n == 0 {\n"
    "        return 0\n"
    "    }\n"
    "    return 1 + deep(n - 1)\n"
    "}\n"
    "\n"
    "fn lookup(key: str) -> str {\n"
    "    return setting(key) + \"/\" + str(len(key))\n"
    "}\n"
    "\n"
    "fn main() {\n"
    "    print(\"main runs only when called\")\n"
    "}\n";

/* bonus(c): the host decides how much each byte is worth; user counts the calls */
static fledge_value bonus(void *user, const fledge_value *args, int32_t n) {
    (void)n;
    (*(int *)user)++;
    return fledge_int(args[0].i && strchr("aeiou", (int)args[0].i) ? 3 : 1);
}

static fledge_value setting(void *user, const fledge_value *args, int32_t n) {
    (void)user; (void)n;
    if (strcmp(args[0].s, "colour") == 0) return fledge_str("green");
    return fledge_error("no such setting");
}

static void call(fledge_program *p, const char *name, fledge_value *args, int n) {
    fledge_value r;
    char *err = NULL;
    int code = fledge_call(p, name, args, n, &r, &err);
    if (code) {
        printf("%s: %d %s\n", name, code, err);
        fledge_free_error(err);
        return;
    }
    switch (r.kind) {
    case FLEDGE_INT: printf("%s: %lld\n", name, (long long)r.i); break;
    case FLEDGE_FLOAT: printf("%s: %g\n", name, r.f); break;
    case FLEDGE_BOOL: printf("%s: %s\n", name, r.i ? "true" : "false"); break;
    case FLEDGE_STR: printf("%s: %.*s (%lld bytes)\n", name, (int)r.len, r.s, (long long)r.len); break;
    default: printf("%s: done\n", name);
    }
}

int main(void) {
    int calls = 0;
    fledge_host("fn bonus(c: int) -> int", bonus, &calls);
    fledge_host("fn setting(key: str) -> str", setting, NULL);

    char *err = NULL;
    fledge_program *bad = fledge_compile("fn f() -> int {\n    return \"x\"\n}\n", &err);
    printf("compile error: %s %s\n", bad ? "no" : "yes", err);
    fledge_free_error(err);

    fledge_program *p = fledge_compile(SOURCE, &err);
    if (!p) {
        printf("%s\n", err);
        return 1;
    }
    fledge_value a[2];
    a[0] = fledge_str("banana");
    call(p, "score", a, 1);
    printf("bonus was called %d times\n", calls);
    a[0] = fledge_str("hi");
    a[1] = fledge_int(3);
    call(p, "shout", a, 2);
    a[0] = fledge_float(1.5);
    a[1] = fledge_int(2);
    call(p, "mean", a, 2);
    a[0] = fledge_int(10000000000LL);
    call(p, "even", a, 1);
    a[0] = fledge_int(1);
    call(p, "item", a, 1);
    a[0] = fledge_int(7);
    call(p, "item", a, 1);
    a[0] = fledge_int(1000);
    call(p, "deep", a, 1);
    a[0] = fledge_int(100000000);
    call(p, "deep", a, 1);
    a[0] = fledge_str("colour");
    call(p, "lookup", a, 1);
    a[0] = fledge_str("size");
    call(p, "lookup", a, 1);
    call(p, "nothing", a, 0);
    a[0] = fledge_int(1);
    call(p, "shout", a, 2);
    call(p, "main", a, 0);
    a[0] = fledge_int(1);
    call(p, "item", a, 1); /* still works after the errors */
    fledge_free(p);
    return 0;
}
