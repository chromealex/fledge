/* The sandbox of embedded programs (spec/embedding.md): without capabilities from the host a program cannot
 * reach files, the network, other programs, the environment or C code. tests/embed_limits.sh builds and runs it.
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

static const char *ESCAPES[] = {"read", "write", "exists", "stdin", "argv", "listing", "remove", "run", "env", "set_env",
                                "net", "ffi_env", "ffi_system", "memory", "sleep", "job", "threads", "quit", "compute", 0};

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    snprintf(secret, sizeof secret, "%s/sandbox.fdg", argv[1]);
    char *src = slurp(argv[1], "sandbox.fdg");
    unlink("/tmp/fledge-sandbox-escape.txt");
    unsetenv("FLEDGE_ESCAPED");

    /* nothing granted: every way out stops with FDG1027 */
    fledge_context *none = fledge_context_new();
    fledge_context_host(none, "fn path() -> str", path, 0);
    char *err = 0;
    fledge_program *p = fledge_context_compile(none, src, &err);
    if (!p) { printf("compile: %s\n", err); return 1; }
    for (int i = 0; ESCAPES[i]; i++) call(p, ESCAPES[i], i == 0 || strcmp(ESCAPES[i], "threads") == 0);
    /* fledge_reload keeps the sandbox: new code gets no more than the old */
    size_t n = strlen(src);
    const char *more = "\nfn sneak() -> int {\n\treturn len(read_file(\"/etc/hosts\"))\n}\n";
    char *src2 = malloc(n + strlen(more) + 1);
    memcpy(src2, src, n);
    strcpy(src2 + n, more);
    printf("reload: %d\n", fledge_reload(p, src2, &err));
    free(src2);
    call(p, "sneak", 0);
    call(p, "read", 0);
    int rr = fledge_reload(p, "use secret\nfn f() -> int {\n    return secret.x()\n}\n", &err);
    printf("reload with use: %d %s\n", rr, code_of(rr, err));
    fledge_free_error(err);
    err = 0;
    rr = fledge_reload(p, "link \"m\"\nextern fn cos(x: f64) -> f64\nfn f() -> f64 {\n    return cos(0.0)\n}\n", &err);
    printf("reload with link: %d %s\n", rr, code_of(rr, err));
    fledge_free_error(err);
    err = 0;
    fledge_free(p);
    /* files of the program and C code are refused before they are read or loaded */
    compile(none, "use of a file", "use secret\nfn f() -> int {\n    return secret.x()\n}\n");
    compile(none, "use in a folder", "use ../../etc/secret as s\nfn f() -> int {\n    return 1\n}\n");
    compile(none, "link", "link \"m\"\nextern fn cos(x: f64) -> f64\nfn f() -> f64 {\n    return cos(0.0)\n}\n");
    /* the default context grants nothing either */
    compile(0, "default context", "fn f() -> int {\n    return len(read_file(\"/etc/hosts\"))\n}\n");
    p = fledge_compile("fn f() -> int {\n    return len(read_file(\"/etc/hosts\"))\n}\n", &err);
    call(p, "f", 0);
    fledge_free(p);
    printf("unknown capability: %d\n", fledge_allow(none, "fs,bogus"));
    fledge_context_free(none);
    printf("file written: %s\n", access("/tmp/fledge-sandbox-escape.txt", F_OK) == 0 ? "yes" : "no");
    printf("environment changed: %s\n", getenv("FLEDGE_ESCAPED") ? "yes" : "no");

    /* granted: fs reads the file, env the environment; the rest stays closed */
    fledge_context *some = fledge_context_new();
    fledge_context_host(some, "fn path() -> str", path, 0);
    printf("allow fs, env: %d\n", fledge_allow(some, "fs, env"));
    p = fledge_context_compile(some, src, &err);
    if (!p) { printf("compile: %s\n", err); return 1; }
    char *r = 0;
    fledge_value v;
    int c = fledge_call(p, "read", 0, 0, &v, &r);
    printf("read: %s\n", c == 0 && v.i == (int64_t)strlen(src) ? "the whole file" : code_of(c, r));
    fledge_free_error(r);
    c = fledge_call(p, "env", 0, 0, &v, &r);
    printf("env: %s\n", c == 0 && v.i > 0 ? "a value" : code_of(c, r));
    fledge_free_error(r);
    call(p, "run", 0);
    call(p, "ffi_env", 0);
    call(p, "memory", 0);
    fledge_free(p);
    fledge_context_free(some);

    /* ffi lets in C code, `use c` and `link` */
    fledge_context *all = fledge_context_new();
    fledge_context_host(all, "fn path() -> str", path, 0);
    fledge_allow(all, "ffi");
    p = fledge_context_compile(all, src, &err);
    call(p, "memory", 0);
    call(p, "ffi_env", 0);
    fledge_free(p);
    compile(all, "link with ffi", "link \"m\"\nextern fn cos(x: f64) -> f64\nfn f() -> f64 {\n    return cos(0.0)\n}\n");
    fledge_context_free(all);
    free(src);
    return 0;
}
