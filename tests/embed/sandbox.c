/* The sandbox of embedded programs (spec/embedding.md): without capabilities from the host a program cannot
 * reach files, the network, other programs, the environment or C code: most ways are refused when it compiles (FDG0018),
 * the rest stops when it runs (FDG1027). tests/embed_limits.sh builds and runs it.
 * Usage: sandbox DIR: DIR has sandbox.fdg. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "fledge.h"

static char *slurp(const char *dir, const char *name) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { printf("cannot read %s\n", path); exit(1); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *s = malloc((size_t)n + 1);
    if (fread(s, 1, (size_t)n, f) != (size_t)n) exit(1);
    s[n] = 0;
    fclose(f);
    return s;
}

static char secret[1024];
static fledge_value path(void *user, const fledge_value *args, int32_t n) { (void)user; (void)args; (void)n; return fledge_str(secret); }

static const char *code_of(int r, const char *err) {
    static char c[8];
    if (r == 0) return "ok";
    const char *p = err ? strstr(err, "\"code\":\"") : 0;
    if (!p) return "?";
    memcpy(c, p + 8, 7);
    c[7] = 0;
    return c;
}
static void call(fledge_program *p, const char *f, int show) {
    char *err = 0;
    fledge_value v = {0};
    int r = fledge_call(p, f, 0, 0, &v, &err);
    if (r == 0) printf("%s: ok %lld\n", f, (long long)v.i);
    else printf("%s: %s\n", f, code_of(r, err));
    if (r && show) printf("  %s\n", err);
    fledge_free_error(err);
}
static void compile(fledge_context *cx, const char *label, const char *src) {
    char *err = 0;
    fledge_program *p = fledge_context_compile(cx, src, &err);
    printf("%s: %s\n", label, p ? "compiled" : code_of(1, err));
    if (!p) printf("  %s\n", err);
    fledge_free(p);
    fledge_free_error(err);
}


/* Ways out, the capability each needs, and whether it can run here when that is granted. */
static const struct { const char *name, *cap; int run; const char *src; } WAYS[] = {
    {"read", "read", 1, "fn f() -> int {\n\treturn len(read_file(path()))\n}\n"},
    {"write", "write", 0, "fn f() -> int {\n\twrite_file(\"/tmp/fledge-sandbox-escape.txt\", \"escaped\")\n\treturn 1\n}\n"},
    {"exists", "read", 1, "fn f() -> int {\n\tif file_exists(\"/etc/hosts\") {\n\t\treturn 1\n\t}\n\treturn 0\n}\n"},
    {"listing", "read", 1, "use fs\n\nfn f() -> int {\n\tif let names = fs.list(\"/\") {\n\t\treturn min(len(names), 1)\n\t}\n\treturn -1\n}\n"},
    {"remove", "write", 0, "use fs\n\nfn f() -> int {\n\tif let _ = fs.remove(\"/tmp/fledge-sandbox-escape.txt\") {\n\t\treturn 1\n\t}\n\treturn -1\n}\n"},
    {"run", "process", 1, "use process\n\nfn f() -> int {\n\tif let out = process.run(\"/bin/echo\", [\"escaped\"]) {\n\t\treturn len(out.out)\n\t}\n\treturn -1\n}\n"},
    {"env", "env", 1, "use process\n\nfn f() -> int {\n\treturn min(len(process.env(\"HOME\") ?? \"\"), 1)\n}\n"},
    {"set_env", "env", 0, "use process\n\nfn f() -> int {\n\tif let _ = process.set_env(\"FLEDGE_ESCAPED\", \"1\") {\n\t\treturn 1\n\t}\n\treturn -1\n}\n"},
    {"net", "net", 0, "use http\n\nfn f() -> int {\n\tif let r = http.get(\"http://127.0.0.1:9/\") {\n\t\treturn r.status\n\t}\n\treturn -1\n}\n"},
    {"extern", "ffi", 1, "extern fn getenv(name: str) -> str\n\nfn f() -> int {\n\treturn min(len(getenv(\"HOME\")), 1)\n}\n"},
    {"system", "ffi", 0, "extern fn system(command: str) -> int\n\nfn f() -> int {\n\treturn system(\"echo escaped\")\n}\n"},
    {"memory", "ffi", 1, "use c\n\nfn f() -> int {\n\tlet p = c.alloc(16)\n\tif c.is_null(p) {\n\t\treturn 0\n\t}\n\treturn 1\n}\n"},
    {"com", "ffi", 1, "use com\n\nfn f() -> int {\n\tlet p = com.alloc(16)\n\tcom.put_i32(p, 0, 7)\n\treturn com.get_i32(p, 0)\n}\n"},
    {"objc", "ffi", 0, "use objc\n\nfn f() -> int {\n\tlet p = objc.cls(\"NSObject\")\n\treturn 1\n}\n"},
    {"vk", "ffi", 0, "use vk\n\nfn f() -> int {\n\tlet m = vk.arena()\n\treturn 1\n}\n"},
    {"gl", "ffi", 0, "use gl\n\nfn f() -> int {\n\tlet p = gl.null()\n\treturn 1\n}\n"},
    {"link", "ffi", 0, "link \"m\"\nextern fn cos(x: f64) -> f64\n\nfn f() -> f64 {\n\treturn cos(0.0)\n}\n"},
};
#define NWAYS (int)(sizeof WAYS / sizeof *WAYS)
static const char *NAMES[] = {"read", "write", "net", "process", "env", "ffi", "llm", "device"};
static const char *LATE[] = {"stdin", "argv", "sleep", "job", "threads", "quit", "compute", 0};

static fledge_context *granted(const char *caps) {
    fledge_context *cx = fledge_context_new();
    fledge_context_host(cx, "fn path() -> str", path, 0);
    char *err = 0;
    if (fledge_allow(cx, caps, &err)) { printf("allow %s: %s\n", caps, err); exit(1); }
    return cx;
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    snprintf(secret, sizeof secret, "%s/sandbox.fdg", argv[1]);
    char *src = slurp(argv[1], "sandbox.fdg"), *err = 0;
    unlink("/tmp/fledge-sandbox-escape.txt");
    unsetenv("FLEDGE_ESCAPED");

    /* each way out: refused with nothing granted, and with everything but the capability it needs */
    fledge_context *none = fledge_context_new();
    fledge_context_host(none, "fn path() -> str", path, 0);
    for (int i = 0; i < NWAYS; i++) {
        char rest[256] = "", need[32];
        for (int k = 0; k < 8; k++)
            if (strcmp(NAMES[k], WAYS[i].cap)) { if (*rest) strcat(rest, ", "); strcat(rest, NAMES[k]); }
        snprintf(need, sizeof need, "needs `%s`", WAYS[i].cap);
        for (int some = 0; some < 2; some++) {
            fledge_context *cx = some ? granted(rest) : none;
            fledge_program *p = fledge_context_compile(cx, WAYS[i].src, &err);
            printf("%s%s: %s%s\n", WAYS[i].name, some ? " with the rest" : "", p ? "compiled" : code_of(1, err), !p && strstr(err, need) ? "" : " ?");
            if (!p && !strstr(err, need)) printf("  %s\n", err);
            fledge_free(p);
            fledge_free_error(err);
            err = 0;
            if (some) fledge_context_free(cx);
        }
    }
    /* what only stops when it runs */
    fledge_program *p = fledge_context_compile(none, src, &err);
    if (!p) { printf("compile: %s\n", err); return 1; }
    for (int i = 0; LATE[i]; i++) call(p, LATE[i], i == 0 || strcmp(LATE[i], "threads") == 0);
    /* fledge_reload keeps the sandbox: new code gets no more than the old */
    size_t n = strlen(src);
    const char *more = "\nfn sneak() -> int {\n\treturn len(read_file(\"/etc/hosts\"))\n}\n";
    char *src2 = malloc(n + strlen(more) + 1);
    memcpy(src2, src, n);
    strcpy(src2 + n, more);
    int rr = fledge_reload(p, src2, &err);
    printf("reload with read_file: %d %s\n", rr, code_of(rr, err));
    fledge_free_error(err);
    err = 0;
    strcpy(src2 + n, "\nfn sneak() -> int {\n\treturn len(read_input())\n}\n");
    printf("reload: %d\n", fledge_reload(p, src2, &err));
    free(src2);
    call(p, "sneak", 0);
    call(p, "stdin", 0);
    rr = fledge_reload(p, "use secret\nfn f() -> int {\n    return secret.x()\n}\n", &err);
    printf("reload with use: %d %s\n", rr, code_of(rr, err));
    fledge_free_error(err);
    err = 0;
    rr = fledge_reload(p, "link \"m\"\nextern fn cos(x: f64) -> f64\nfn f() -> f64 {\n    return cos(0.0)\n}\n", &err);
    printf("reload with link: %d %s\n", rr, code_of(rr, err));
    fledge_free_error(err);
    err = 0;
    fledge_free(p);
    /* files of the program are refused before they are read, also with `read` for some paths only */
    compile(none, "use of a file", "use secret\nfn f() -> int {\n    return secret.x()\n}\n");
    compile(none, "use in a folder", "use ../../etc/secret as s\nfn f() -> int {\n    return 1\n}\n");
    fledge_context *some = granted("read:./data");
    compile(some, "use with read:./data", "use secret\nfn f() -> int {\n    return secret.x()\n}\n");
    /* The host directory contains json.fdg. Only the standard module is visible here. */
    const char *standard = "fn f() -> str = json.quote(\"test\")\n";
    compile(none, "standard without read", standard);
    compile(some, "standard with scoped read", standard);
    fledge_context_free(some);
    compile(none, "globals", "var n = 1\nfn f() -> int {\n    n += 1\n    return n\n}\n");
    /* `allow` lines of the program grant nothing, and the default context grants nothing either */
    compile(none, "allow line", "allow read\nfn f() -> int {\n    return len(read_file(\"/etc/hosts\"))\n}\n");
    compile(0, "default context", "fn f() -> int {\n    return len(read_file(\"/etc/hosts\"))\n}\n");
    printf("unknown capability: %d\n", fledge_allow(none, "fs,bogus", &err));
    fledge_free_error(err);
    err = 0;
    fledge_context_free(none);

    /* granted: each way that can run here runs; a program in another context stays closed */
    for (int i = 0; i < NWAYS; i++) {
        if (!WAYS[i].run) continue;
        fledge_context *cx = granted(WAYS[i].cap);
        p = fledge_context_compile(cx, WAYS[i].src, &err);
        if (!p) { printf("%s granted: %s\n", WAYS[i].name, err); continue; }
        char *r = 0;
        fledge_value v = {0};
        int c = fledge_call(p, "f", 0, 0, &v, &r);
        if (c == 0 && strcmp(WAYS[i].name, "read") == 0) printf("read granted: %s\n", v.i == (int64_t)strlen(src) ? "the whole file" : "?");
        else printf("%s granted: %s %lld\n", WAYS[i].name, code_of(c, r), (long long)v.i);
        fledge_free_error(r);
        fledge_free(p);
        fledge_context_free(cx);
    }
    /* paths are checked in each program by its own grant, one after the other */
    fledge_context *data = granted("read:/nowhere"), *all = granted("read");
    fledge_program *a = fledge_context_compile(data, WAYS[0].src, &err), *b = fledge_context_compile(all, WAYS[0].src, &err);
    for (int i = 0; i < 2; i++) { call(a, "f", 0); call(b, "f", 0); }
    fledge_free(a);
    fledge_free(b);
    fledge_context_free(data);
    fledge_context_free(all);
    fledge_context *proc = granted("process");
    p = fledge_context_compile(proc, src, &err);
    call(p, "stdin", 0);
    call(p, "threads", 0);
    fledge_free(p);
    fledge_context_free(proc);
    printf("file written: %s\n", access("/tmp/fledge-sandbox-escape.txt", F_OK) == 0 ? "yes" : "no");
    printf("environment changed: %s\n", getenv("FLEDGE_ESCAPED") ? "yes" : "no");
    free(src);
    return 0;
}
