// An error in the middle of a copy for another thread: the thread has its own memory again, and nothing of the copy stays.
// Usage: copies deep | copies memory (malloc gives null at each place in turn; for AddressSanitizer)
#define _GNU_SOURCE // as in src/runtime.c, which comes after the first header here
#include <stdlib.h>
#if defined(__APPLE__)
#include <malloc/malloc.h>
#define SIZE(p) malloc_size(p)
#elif defined(_WIN32)
#include <malloc.h>
#define SIZE(p) _msize(p)
#else
#include <malloc.h>
#define SIZE(p) malloc_usable_size(p)
#endif
static __thread int left = -1; // so many calls of malloc and calloc work
static long large;             // bytes in blocks of 4 KB and more that nobody has freed (strdup and realloc give smaller ones here)
static void *more(void *p, int by) {
    size_t n = p ? SIZE(p) : 0;
    if (n >= 4096) __atomic_add_fetch(&large, by * (long)n, __ATOMIC_RELAXED);
    return p;
}
static int none(void) { return left >= 0 && left-- == 0; }
static void *some_malloc(size_t n) { return none() ? 0 : more(malloc(n), 1); }
static void *some_calloc(size_t n, size_t z) { return none() ? 0 : more(calloc(n, z), 1); }
static void some_free(void *p) { free(more(p, -1)); }
#define malloc some_malloc
#define calloc some_calloc
#define free some_free
#include "../../src/runtime.c"
#undef malloc
#undef calloc
#undef free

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
static int waiting(void) { return chan->tail / 2 != chan->head; } // single-threaded here
static tn_mx *mx;
static tn_str *big, *empty;     // big: more than TN_SMALL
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

static int bad, loops; // loops: 1, each try in a loop of its own; 2, all of them in one; 3, both
static void fail(const char *name, const char *what, const char *more) { printf("FAIL %s: %s %s\n", name, what, more ? more : ""); bad = 1; }
// f in a loop that frees each round (src/own.rs), which an error in f leaves; the round has a text with a block of its own
static void in_loop(void *cl) {
    tn_side s;
    tn_side_enter_f(&s);
    tn_str *t = tn_append(empty, 0, big);
    ((void (**)(void *))cl)[1](cl);
    if (t->len != big->len || t->d[t->len - 1] != 'x') fail("a loop", "the text of the round is not there any more", 0);
    tn_side_exit(&s);
}
// runs f; `want` stands in the error, null: it may end well
static int try(const char *name, void (*f)(void *), const char *want) {
    void *cl[2] = { (void *)(loops & 1 ? in_loop : f), (void *)f };
    tn_side *sides = tn_sides;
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
    if (tn_sides != sides) fail(name, "the thread is in another loop after the error", 0);
    if (tn_copies) fail(name, "a copy still runs", 0);
    if (tn_left.chunk || tn_left.bigs || tn_left_blocks) fail(name, "what the copy left is still there after the error is caught", 0);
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
    tn_group range = {0};
    range.lo = INT64_MIN;
    range.hi = INT64_MAX;
    range.parts = 2;
    if (tn_part_bound(&range, 0) != INT64_MIN || tn_part_bound(&range, 1) != -1 ||
        tn_part_bound(&range, 2) != INT64_MAX) { puts("FAIL full range partition"); return 1; }
    range.lo = -5;
    range.hi = 5;
    range.parts = 3;
    if (tn_part_bound(&range, 1) != -2 || tn_part_bound(&range, 2) != 1) { puts("FAIL uneven partition"); return 1; }
    int deep = argc > 1 && !strcmp(argv[1], "deep");
    tn_init();
    tn_gspare_n[0] = tn_gspare_n[1] = tn_gspare_n[2] = 1 << 20; // free chunks go back at once, so that the memory counted below is only what is kept
    nested = text("a 8 0");
    closure = text("f 24 1 16 1|a 8 1");
    chan = tn_chan_new(1, 0);
    value = chain(deep ? 1000000 : 60);
    empty = text(""); // one for all: the leak check on Linux sees the others
    big = text("");
    big = (realloc)(big, sizeof *big + 100008);
    big->len = 100000; memset(big->d, 'x', 100000);
    for (loops = 0; loops < 4 && !bad; loops++) {
        tn_side s;
        if (loops & 2) tn_side_enter_f(&s);
        if (deep) {
            long before = 0;
            for (int i = 0; i < 30 && !bad; i++) {
                try("send", run_send, "FDG1009");
                try("mutex", run_mutex, "FDG1009");
                try("spawn", run_spawn, "FDG1009");
                try("a function for C", run_hand, "FDG1009");
                if (i < 3) try("the result of a task", run_result, "FDG1009");
                if (i == 4) before = (large >> 20);
            }
            if ((large >> 20) - before > 16) { printf("FAIL the errors keep memory: %ld MB, then %ld MB\n", before, (large >> 20)); bad = 1; }
        } else {
            static const struct { const char *name; void (*f)(void *); } all[] = { { "send", run_send }, { "receive", run_receive }, { "mutex", run_mutex },
                { "lock", run_lock }, { "a function for C", run_hand } };
            mx = tn_mutex(value, nested);
            for (size_t k = 0; k < sizeof all / sizeof *all; k++)
                for (int n = 0; n < 40 && !bad; n++) {
                    if (all[k].f == run_send && waiting()) run_receive(0);
                    if (all[k].f == run_receive && !waiting()) run_send(0);
                    left = n;
                    if (!try(all[k].name, all[k].f, 0)) break;
                    if (n == 39) fail(all[k].name, "never ends well", 0);
                }
        }
        for (int i = 0; i < 20 && !bad; i++) try("the sums of a parallel for", run_sums, "FDG1002");
        if (loops & 2 && !bad) tn_side_exit(&s);
        if (bad) printf("FAIL with loops %d\n", loops);
    }
    if (!bad) puts("copies: passed");
    return bad;
}
