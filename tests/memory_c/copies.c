// An error in the middle of a copy for another thread: the thread has its own memory again, and nothing of the copy stays.
// Usage: copies deep | copies memory (malloc gives null at each place in turn; for AddressSanitizer)
#define _GNU_SOURCE // as in src/runtime.c, which comes after the first header here
#include <stdlib.h>
static __thread int left = -1; // so many calls of malloc and calloc work
static int none(void) { return left >= 0 && left-- == 0; }
static void *some_malloc(size_t n) { return none() ? 0 : malloc(n); }
static void *some_calloc(size_t n, size_t z) { return none() ? 0 : calloc(n, z); }
#define malloc some_malloc
#define calloc some_calloc
#include "../../src/runtime.c"
#undef malloc
#undef calloc
#include <sys/resource.h>

static tn_str *text(const char *s) {
    size_t n = strlen(s);
    tn_str *t = (malloc)(sizeof *t + n + 8);
    t->len = (int32_t)n;
    memcpy(t->d, s, n);
    return t;
}
static tn_str *nested, *closure; // an array of such arrays; a function value that holds one
static tn_arr *value;            // one item of that type
static tn_chan *chan;
static tn_mx *mx;
static void run_send(void *cl) { (void)cl; tn_send(chan, value, nested, 1, 0); }
static void run_mutex(void *cl) { (void)cl; tn_mutex(value, nested); }
static void run_lock(void *cl) { (void)cl; tn_lock(mx, nested, 1); }
static void run_receive(void *cl) { (void)cl; tn_desc d; tn_desc_of(&d, nested); int64_t to; tn_receive(chan, &d, 0, (char *)&to, 1); tn_desc_done(&d); }
typedef struct { void *f; tn_str *desc; void *held; } fn_value;
static void task(void *cl, tn_arr *out) { (void)cl; (void)out; }
static void run_spawn(void *cl) { (void)cl; fn_value v = { (void *)task, closure, *(void **)value->p }; tn_wait(tn_spawn(&v, closure, text(""), 1), text(""), 1); }
static void run_hand(void *cl) { (void)cl; fn_value v = { (void *)task, closure, *(void **)value->p }; tn_fn_drop(tn_hand(&v)); }
static void gives(void *cl, tn_arr *out) { *out = *(tn_arr *)((fn_value *)cl)->held; }
static void run_result(void *cl) { (void)cl; fn_value v = { (void *)gives, text("f 24 0"), value }; tn_wait(tn_spawn(&v, v.desc, nested, 1), nested, 1); }
static void part(void *cl, int64_t a, int64_t b, tn_arr *sums) { (void)cl; (void)b; ((int64_t *)sums->p)[0]++; if (a == 0) tn_panic(2, 1, 0, 0); }
static void run_sums(void *cl) { (void)cl; void *f[2] = { (void *)part, 0 }; tn_par_for(0, 64, f, 3, 0); }

static long peak(void) {
    struct rusage u;
    getrusage(RUSAGE_SELF, &u);
#ifdef __APPLE__
    return (long)(u.ru_maxrss >> 20);
#else
    return (long)(u.ru_maxrss >> 10);
#endif
}
static int bad;
static void fail(const char *name, const char *what, const char *more) { printf("FAIL %s: %s %s\n", name, what, more ? more : ""); bad = 1; }
// runs f; `want` stands in the error, null: it may end well
static int try(const char *name, void (*f)(void *), const char *want) {
    void *cl[2] = { (void *)f, 0 };
    char *mark = tn_mark(), *in = tn_cur;
    char *e = tn_run_guarded(cl, 0, 0, 0, 0);
    left = -1;
    int stopped = e != 0;
    if (want && !(e && strstr(e, want))) fail(name, "wanted another error, got", e);
    if (!tn_now_chunk || in < (char *)tn_now_chunk || in > tn_now_chunk->end) {
        tn_chunk *c = tn_now_chunk;
        while (c && (in < (char *)c || in > c->end)) c = c->before;
        if (!c) fail(name, "the thread is in other memory after the error", 0);
    }
    if (tn_copies) fail(name, "a copy still runs", 0);
    free(e);
    tn_unlock_to(0);
    if (mx) mx->held = 0;
    if (!bad) tn_release(mark);
    return stopped;
}
static tn_arr *chain(int depth) {
    tn_arr *a = tn_arr_new(0, 8, 0);
    for (int i = 0; i < depth; i++) { tn_arr *b = tn_arr_new(1, 8, 0); *(void **)b->p = a; a = b; }
    return a;
}

int main(int argc, char **argv) {
    int deep = argc > 1 && !strcmp(argv[1], "deep");
    tn_bytes_init();
    tn_thread_init();
    nested = text("a 8 0");
    closure = text("f 24 1 16 1|a 8 1");
    chan = tn_chan_new(1, 0);
    value = chain(deep ? 1000000 : 60);
    if (deep) {
        long before = 0;
        for (int i = 0; i < 60 && !bad; i++) {
            try("send", run_send, "FDG1009");
            try("mutex", run_mutex, "FDG1009");
            try("spawn", run_spawn, "FDG1009");
            try("a function for C", run_hand, "FDG1009");
            if (i < 3) try("the result of a task", run_result, "FDG1009");
            if (i == 4) before = peak();
        }
        if (peak() - before > 40) { printf("FAIL the errors keep memory: %ld MB, then %ld MB\n", before, peak()); bad = 1; }
    } else {
        static const struct { const char *name; void (*f)(void *); } all[] = { { "send", run_send }, { "receive", run_receive }, { "mutex", run_mutex },
            { "lock", run_lock }, { "a function for C", run_hand } };
        mx = tn_mutex(value, nested);
        for (size_t k = 0; k < sizeof all / sizeof *all; k++)
            for (int n = 0; n < 40 && !bad; n++) {
                if (all[k].f == run_send && chan->n) run_receive(0);
                if (all[k].f == run_receive && !chan->n) run_send(0);
                left = n;
                if (!try(all[k].name, all[k].f, 0)) break;
                if (n == 39) fail(all[k].name, "never ends well", 0);
            }
    }
    for (int i = 0; i < 20 && !bad; i++) try("the sums of a parallel for", run_sums, "FDG1002");
    if (!bad) puts("copies: passed");
    return bad;
}
