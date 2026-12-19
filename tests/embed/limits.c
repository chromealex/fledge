/* Limits of embedded programs (spec/embedding.md): memory, steps, time, stack, stopping from another thread,
 * independent contexts, and memory that a runtime error must not leak. tests/embed_limits.sh builds and runs it.
 * Usage: limits DIR [det STEPS]: DIR has limits.fdg; `det` only prints what a step limit lets walk() say. */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef _WIN32
#define PSAPI_VERSION 2 /* GetProcessMemoryInfo is in kernel32 */
#include <windows.h>
#include <psapi.h>
#else
#include <sys/resource.h>
#endif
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

/* note(s): what the script says goes here */
static char said[1 << 20];
static size_t nsaid;
static fledge_value note(void *user, const fledge_value *args, int32_t n) {
    (void)user; (void)n;
    size_t k = (size_t)args[0].len;
    if (nsaid + k + 1 < sizeof said) { memcpy(said + nsaid, args[0].s, k); nsaid += k; said[nsaid++] = '\n'; }
    return fledge_int(0);
}
static fledge_value setting_a(void *user, const fledge_value *args, int32_t n) { (void)user; (void)args; (void)n; return fledge_int(1); }
static fledge_value setting_b(void *user, const fledge_value *args, int32_t n) { (void)user; (void)args; (void)n; return fledge_int(2); }

/* the code of an error, "FDG1023" from its JSON; "ok" for none */
static const char *code_of(int r, char *err) {
    static char c[8];
    if (r == 0) return "ok";
    const char *p = err ? strstr(err, "\"code\":\"") : 0;
    if (!p) return "?";
    memcpy(c, p + 8, 7);
    c[7] = 0;
    return c;
}
/* call f with one int (or none when arg < 0) and print what came out */
static int64_t call(fledge_program *p, const char *f, int64_t arg, const char *label) {
    char *err = 0;
    fledge_value v = {0}, a = fledge_int(arg);
    int r = fledge_call(p, f, &a, arg < 0 ? 0 : 1, &v, &err);
    if (label) {
        if (r == 0) printf("%s: ok %lld\n", label, (long long)v.i);
        else printf("%s: %s\n", label, code_of(r, err));
    }
    if (r && label && strstr(label, "json")) printf("  %s\n", err);
    fledge_free_error(err);
    return r ? -1 : v.i;
}
static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + (double)t.tv_nsec * 1e-9;
}
static long max_rss_mb(void) {
#ifdef _WIN32
    PROCESS_MEMORY_COUNTERS m;
    if (!GetProcessMemoryInfo(GetCurrentProcess(), &m, sizeof m)) { printf("no memory numbers\n"); exit(1); }
    return (long)(m.PeakWorkingSetSize >> 20);
#else
    struct rusage u;
    getrusage(RUSAGE_SELF, &u);
#ifdef __APPLE__
    return u.ru_maxrss >> 20; /* bytes */
#else
    return u.ru_maxrss >> 10; /* KB */
#endif
#endif
}

static fledge_program *interrupted;
static void *stopper(void *x) {
    (void)x;
    struct timespec t = {0, 30 * 1000000};
    nanosleep(&t, 0);
    fledge_interrupt(interrupted);
    return 0;
}

/* walk() with a step limit: what it said, the error and the steps, as one text */
static char *walk(fledge_program *p, uint64_t steps) {
    nsaid = 0;
    fledge_set_steps(p, steps);
    char *err = 0;
    int r = fledge_call(p, "walk", 0, 0, 0, &err);
    char *out = malloc(nsaid + 1024);
    snprintf(out, nsaid + 1024, "%.*s%d %s steps %llu\n", (int)nsaid, said, r, err ? err : "", (unsigned long long)fledge_steps(p));
    fledge_free_error(err);
    fledge_set_steps(p, 0);
    return out;
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    char *src = slurp(argv[1], "limits.fdg");
    fledge_context *cx = fledge_context_new();
    fledge_context_host(cx, "fn note(s: str) -> int", note, 0);
    fledge_context_host(cx, "fn setting() -> int", setting_a, 0);
    char *err = 0;
    fledge_program *p = fledge_context_compile(cx, src, &err);
    if (!p) { printf("compile: %s\n", err); return 1; }

    if (argc > 3 && strcmp(argv[2], "det") == 0) {
        char *w = walk(p, strtoull(argv[3], 0, 10));
        fputs(w, stdout);
        return 0;
    }

    /* memory: each stops with FDG1023, and the program works afterwards */
    fledge_set_memory(p, 8 << 20);
    call(p, "grow", -1, "memory grow");
    call(p, "text", -1, "memory text");
    call(p, "table", -1, "memory table");
    call(p, "big", 10000000, "memory big array");
    call(p, "zeros", 10000000, "memory zeroed array");
    call(p, "big", 100000, "memory small enough");
    /* counted to the byte: 1.9 million ints (7.6 MB) fit in 8 MB, 2.2 million do not */
    call(p, "big", 1900000, "memory near the limit");
    call(p, "big", 2200000, "memory just over");
    call(p, "small", -1, "after the limit");
    /* repeated: what a stopped call held is freed, so the process does not grow */
    long before = max_rss_mb();
    for (int i = 0; i < 300; i++) { call(p, "grow", -1, 0); call(p, "text", -1, 0); call(p, "table", -1, 0); }
    long grew = max_rss_mb() - before;
    /* 900 calls of 8 MB each that were not freed would be 7 GB; malloc keeps some memory for itself */
    printf("memory after 900 stopped calls: %s\n", grew < 200 ? "freed" : "grew");
    if (grew >= 200) printf("  grew by %ld MB\n", grew);
    fledge_set_memory(p, 0);

    /* steps */
    fledge_set_steps(p, 100000);
    call(p, "spin", -1, "steps spin");
    fledge_set_steps(p, 2000); /* less deep than the stack allows */
    call(p, "forever", 0, "steps recursion");
    fledge_set_steps(p, 100000);
    call(p, "fib", 15, "steps enough");
    uint64_t s1 = fledge_steps(p);
    call(p, "fib", 15, 0);
    printf("steps of fib(15) the same twice: %s\n", s1 == fledge_steps(p) && s1 > 0 ? "yes" : "no");
    fledge_set_steps(p, 0);
    /* without limits a call counts nothing: it runs the code that does not count */
    call(p, "fib", 15, 0);
    printf("steps counted without limits: %s\n", fledge_steps(p) == 0 ? "no" : "yes");

    /* the same step limit stops at the same place with the same output; more steps go further */
    char *a = walk(p, 54321), *b = walk(p, 54321), *c = walk(p, 54321), *d = walk(p, 99999);
    printf("same steps, same stop: %s\n", strcmp(a, b) == 0 && strcmp(b, c) == 0 ? "yes" : "no");
    size_t said_a = (size_t)(strstr(a, "101 {") - a);
    printf("more steps, further: %s\n", strlen(d) > strlen(a) && strncmp(a, d, said_a) == 0 ? "yes" : "no");
    printf("stops with: %s\n", strstr(a, "FDG1024") ? "FDG1024" : "?");

    /* time */
    fledge_set_time(p, 50000);
    double t = now();
    call(p, "spin", -1, "time spin");
    t = now() - t;
    printf("stopped in time: %s\n", t >= 0.045 && t < 2 ? "yes" : "no");
    call(p, "fib", 10, "time enough");
    fledge_set_time(p, 0);

    /* another thread stops the call; it counts steps for that */
    interrupted = p;
    fledge_set_interruptible(p, 1);
    pthread_t th;
    pthread_create(&th, 0, stopper, 0);
    t = now();
    call(p, "spin", -1, "interrupt spin");
    t = now() - t;
    pthread_join(th, 0);
    printf("interrupted soon: %s\n", t < 2 ? "yes" : "no");
    call(p, "fib", 10, "after interrupt");
    fledge_set_interruptible(p, 0);

    /* stack */
    fledge_set_stack(p, 64 << 10);
    call(p, "deep", 300000, "stack deep");
    fledge_set_stack(p, 1 << 20);
    call(p, "deep", 100, "stack enough");

    /* contexts: their own host functions, and each program its own limits */
    fledge_context *cx2 = fledge_context_new();
    fledge_context_host(cx2, "fn note(s: str) -> int", note, 0);
    fledge_context_host(cx2, "fn setting() -> int", setting_b, 0);
    fledge_program *q = fledge_context_compile(cx2, src, &err);
    if (!q) { printf("compile: %s\n", err); return 1; }
    fledge_context_free(cx2); /* programs keep working */
    call(p, "level", -1, "context a");
    call(q, "level", -1, "context b");
    fledge_set_steps(q, 1000);
    call(q, "spin", -1, "b with steps");
    call(p, "fib", 20, "a without");
    fledge_set_memory(p, 1 << 20);
    call(p, "grow", -1, "a with memory");
    call(q, "big", 1000000, "b without");
    fledge_free(q);

    /* fledge_reload keeps the limits and the host functions: new code is limited as the old */
    size_t n = strlen(src);
    const char *more = "\nfn spin2() -> long {\n\tvar i: long = 1\n\twhile true {\n\t\ti += 2\n\t}\n\treturn i\n}\n"
                       "fn grow2() -> int {\n\tvar xs: [int] = []\n\twhile true {\n\t\tpush(xs, 2)\n\t}\n\treturn len(xs)\n}\n";
    char *src2 = malloc(n + strlen(more) + 1);
    memcpy(src2, src, n);
    strcpy(src2 + n, more);
    int rr = fledge_reload(p, src2, &err);
    printf("reload: %d\n", rr);
    if (rr) printf("  %s\n", err);
    free(src2);
    fledge_set_steps(p, 5000);
    call(p, "spin2", -1, "reloaded with steps");
    fledge_set_steps(p, 0);
    fledge_set_memory(p, 1 << 20);
    call(p, "grow2", -1, "reloaded with memory");
    fledge_set_memory(p, 0);
    fledge_set_time(p, 20000);
    call(p, "spin2", -1, "reloaded with time");
    fledge_set_time(p, 0);
    call(p, "level", -1, "reloaded host function");

    /* a runtime error frees what the frames it skips held */
    fledge_set_memory(p, 0);
    for (int i = 0; i < 2000; i++) call(p, "crash", 200, 0);
    before = max_rss_mb();
    for (int i = 0; i < 20000; i++) call(p, "crash", 200, 0);
    grew = max_rss_mb() - before;
    /* before: a few hundred bytes for each call, 250 MB here in the tree interpreter (FLEDGE_TREE=1) */
    printf("errors leak: %s\n", grew < 32 ? "no" : "yes");
    if (grew >= 32) printf("  grew by %ld MB\n", grew);
    call(p, "crash", 3, "crash");

    fledge_free(p);
    fledge_context_free(cx);
    free(src);
    return 0;
}
