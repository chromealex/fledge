/* Large data that callbacks make for older arrays (tn_loose_add in src/runtime.c): it must end with the memory of the
   array, whichever way that is given back, and only once. tests/objc.sh builds this with AddressSanitizer, with the C
   of a program in PROGRAM. Programs do not reach the plain releases: a callback gets at an array only through something
   that outlives the call, so the array is in no region that a function or a round of a loop ends. Only keep loops,
   tasks and library calls end such memory. The runtime does not rely on that. */
#define main program_main
#include PROGRAM
#undef main
#include <sanitizer/asan_interface.h>
static int bad;
#define CHECK(c) do { if (!(c)) { printf("line %d: %s\n", __LINE__, #c); bad = 1; } } while (0)
static tn_arr *array(void) {
    tn_arr *a = tn_alloc(sizeof *a);
    memset(a, 0, sizeof *a);
    return a;
}
static void fill(tn_arr *a, int n) {
    for (int i = 0; i < n; i++) {
        if (a->len == a->cap) tn_grow(a, 8);
        ((int64_t *)a->p)[a->len++] = i;
    }
}
/* what a callback does that appends to a */
static char *grown(tn_arr *a) {
    tn_cb_enter(0, 0);
    fill(a, 5000);
    tn_cb_leave(0);
    CHECK(tn_loose_n > 0);
    return a->p;
}
/* other data in the memory that was given back: a wild pointer for whoever still takes it for an array */
static void reuse(int n) {
    for (int i = 0; i < n; i++) memset(tn_alloc(256), 0x5a, 256);
}
#define FREED(p) (__asan_address_is_poisoned(p) != 0)
static void in_arena(void) {
    tn_alloc(64);
    /* a release within a chunk, then one over several chunks */
    for (int far = 0; far < 2; far++) {
        char *m = tn_mark();
        char *p = grown(array());
        if (far) reuse(20000);
        tn_release(m);
        CHECK(FREED(p) && tn_loose_n == 0);
        reuse(100);
    }
    /* a loop inside must not end the data of an array outside */
    tn_arr *out = array();
    char *m = tn_mark(), *p = grown(out);
    reuse(100);
    tn_release(m);
    CHECK(!FREED(p) && tn_loose_n == 1 && ((int64_t *)out->p)[4999] == 4999);
    /* the arena of a keep loop */
    tn_side s;
    tn_side_enter(&s);
    char *q = grown(array());
    tn_side_exit(&s);
    CHECK(FREED(q) && !FREED(p) && tn_loose_n == 1);
    /* the array gives its data away and grows again in its own region: only the new record may free it */
    m = tn_mark();
    tn_arr *a = array();
    grown(a);
    tn_arr *b = tn_take_data(a, 8);
    fill(a, 5000);
    CHECK(tn_loose_n == 1 && b->len == 5000);
    p = a->p; q = b->p;
    tn_release(m);
    CHECK(FREED(p) && FREED(q) && tn_loose_n == 1);
}
int main(int argc, char **argv) {
    tn_init();
    tn_set_args(argc, argv);
    /* what a task does: an arena of its own that is freed at its end */
    tn_arena before, own = { 0 };
    tn_arena_get(&before);
    tn_arena_set(&own);
    in_arena();
    tn_arena_get(&own);
    tn_arena_set(&before);
    tn_arena_free(&own);
    CHECK(tn_loose_n == 0);
    puts(bad ? "ends: failed" : "ends ok");
    return bad;
}
