/* A program with a memory limit whose callbacks from Objective-C grow arrays (tests/objc.sh): the limit counts what
   callbacks make, a stop inside one leaves nothing behind that a later call could free wrongly. */
#include <stdio.h>
#include <string.h>
#include <sys/resource.h>
#include "fledge.h"
static const char *src =
    "use objc\n"
    "extern fn msg_each(o: objc.id, s: ptr, b: objc.id) = \"objc_msgSend\"\n"
    "extern fn each_block(f: fn(objc.id, long, ptr)) -> ptr = \"fdg_objc_block\"\n"
    "fn fill(a: [int], n: int) {\n\tfor i in 0..n {\n\t\tpush(a, i)\n\t}\n}\n"
    "fn grow(n: int) -> int {\n"
    "\tlet a: [int] = []\n"
    "\tlet f: fn(objc.id, long, ptr) = (o, i, stop) => fill(a, n)\n"
    "\tmsg_each(objc.send1(objc.cls(\"NSArray\"), \"arrayWithObject:\", objc.nsstr(\"x\")), objc.sel(\"enumerateObjectsUsingBlock:\"), objc.take(each_block(f)))\n"
    "\treturn len(a)\n}\n"
    "fn main() {\n}\n";
static int call(fledge_program *p, int64_t n, const char *want) {
    fledge_value v = {0}, a = fledge_int(n);
    char *err = 0;
    int r = fledge_call(p, "grow", &a, 1, &v, &err);
    int ok = want ? r == 101 && err && strstr(err, want) : r == 0 && v.i == n;
    if (!ok) printf("grow(%lld): %d %lld %s\n", (long long)n, r, (long long)v.i, err ? err : "");
    fledge_free_error(err);
    return ok;
}
/* Programs one after the other, with other selectors in the place of the freed ones. */
static int selectors(int jit) {
    char *err = 0;
    fledge_context *c = fledge_context_new();
    if (fledge_allow(c, "all", &err)) { printf("allow: %s\n", err); return 0; }
    fledge_context_jit(c, jit);
    for (int i = 0; i < 40; i++) {
        char s[512];
        snprintf(s, sizeof s, "use objc\nextern fn msg(o: objc.id, s: ptr) -> ptr = \"objc_msgSend\"\n"
            "fn go(t: str) -> str {\n\treturn objc.text(objc.take(msg(objc.nsstr(t), objc.sel(\"%s\"))))\n}\n", i % 2 ? "uppercaseString" : "lowercaseString");
        fledge_program *p = fledge_context_compile(c, s, &err);
        if (!p) { printf("compile: %s\n", err); return 0; }
        fledge_value v = {0}, a = fledge_str("Name");
        const char *want = i % 2 ? "NAME" : "name";
        if (fledge_call(p, "go", &a, 1, &v, &err)) { printf("go: %s\n", err); return 0; }
        if (v.len != 4 || memcmp(v.s, want, 4)) { printf("selectors, jit %d, program %d: %.*s, not %s\n", jit, i, (int)v.len, v.s, want); return 0; }
        fledge_free(p);
    }
    fledge_context_free(c);
    return 1;
}
int main(void) {
    if (!selectors(0) || !selectors(1)) return 1;
    char *err = 0;
    fledge_context *c = fledge_context_new();
    if (fledge_allow(c, "all", &err)) { printf("allow: %s\n", err); return 1; }
    fledge_context_jit(c, 1);
    fledge_program *p = fledge_context_compile(c, src, &err);
    if (!p) { printf("compile: %s\n", err); return 1; }
    for (int i = 0; i < 500; i++) {
        fledge_set_memory(p, 1 << 20);
        if (!call(p, 1000, 0) || !call(p, 20000, 0) || !call(p, 1000000, "FDG1023")) return 1;
        fledge_set_memory(p, 1 << 13);
        if (!call(p, 2000, "FDG1023")) return 1; /* the first buffer outside the chunks is the one too much */
        fledge_set_memory(p, 0);
        if (!call(p, 100000, 0)) return 1;
    }
    fledge_free(p);
    fledge_context_free(c);
    struct rusage r;
    getrusage(RUSAGE_SELF, &r);
    printf("ok %ld\n", (long)(r.ru_maxrss >> 20));
    return 0;
}
