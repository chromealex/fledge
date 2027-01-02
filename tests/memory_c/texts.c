// The table of texts in blocks of their own (src/runtime.c, tn_text_put) against a plain list: blocks that collide,
// entries taken out in the middle of a run and at the end of the table, growth, and no memory for it.
#define _GNU_SOURCE // as in src/runtime.c, which comes after the first header here
#include <stdlib.h>
static int no_memory;
static void *some_calloc(size_t n, size_t z) { return no_memory ? 0 : calloc(n, z); }
#define calloc some_calloc
#include "../../src/runtime.c"
#undef calloc

enum { N = 4000 };
static const void *have[N];
static tn_bigrec recs[N];
static int count;
static int find(const void *b) { for (int i = 0; i < count; i++) if (have[i] == b) return i; return -1; }
static void check(const char *what, uintptr_t b) {
    int i = find((void *)b), got = 0;
    if (tn_texts.cap) { const tn_text_at *t = &tn_texts.at[tn_text_slot((void *)b)]; got = t->block && t->rec == recs[i < 0 ? 0 : i].owner; }
    if (got != (i >= 0)) { printf("FAIL %s: block %llx is %sin the table\n", what, (unsigned long long)b, i < 0 ? "still " : "not "); exit(1); }
    if (i >= 0 && (b - tn_ar.text_lo > tn_ar.text_span || b + 16 - tn_ar.text_lo > tn_ar.text_span)) { printf("FAIL %s: outside the range\n", what); exit(1); }
}
// recs[i].owner stands for the record itself here: an address that is never read
static void put(uintptr_t b) { int i = find((void *)b); if (i < 0) { i = count++; have[i] = (void *)b; } recs[i].owner = (void *)(b + 1); tn_text_put((void *)b, recs[i].owner); }
static void gone(uintptr_t b) { int i = find((void *)b); tn_text_gone((void *)b, recs[i].owner); count--; have[i] = have[count]; recs[i] = recs[count]; }
static uint32_t rnd(void) { static uint64_t x = 88172645463325252u; x ^= x << 13; x ^= x >> 7; x ^= x << 17; return (uint32_t)(x >> 16); }

int main(void) {
    // runs of blocks with the same home, among them the last slot: the run goes on at the first one
    static uintptr_t same[64][4];
    put(16); gone(16); // now the table has its first size
    int full = 0, n[64] = { 0 };
    for (uintptr_t b = 16; full < 64; b += 16) { int h = (int)tn_text_home((void *)b); if (n[h] < 4) { same[h][n[h]++] = b; if (n[h] == 4) full++; } }
    for (int h = 0; h < 64; h++)
        for (int out = 0; out < 24; out++) { // all orders of taking out four
            for (int k = 0; k < 4; k++) put(same[h][k]);
            put(same[(h + 1) % 64][0]); put(same[(h + 2) % 64][0]);
            int left[4] = { 0, 1, 2, 3 }, o = out;
            for (int k = 4; k; k--) {
                int at = o % k; o /= k;
                gone(same[h][left[at]]); left[at] = left[k - 1];
                for (int j = 0; j < 4; j++) check("collisions", same[h][j]);
                check("collisions", same[(h + 1) % 64][0]); check("collisions", same[(h + 2) % 64][0]);
            }
            gone(same[(h + 1) % 64][0]); gone(same[(h + 2) % 64][0]);
            if (tn_texts.n || tn_texts.cap != 64) { printf("FAIL collisions: %lld left\n", (long long)tn_texts.n); return 1; }
        }
    // at random, with growth; a wrong record takes nothing out
    for (int k = 0; k < 60000; k++) {
        uintptr_t b = 16 * (1 + (uintptr_t)(rnd() % 6000));
        int i = find((void *)b);
        if (i >= 0 && (count > 3000 || rnd() % 2)) { tn_text_gone((void *)b, &recs[0]); check("another record", b); gone(b); }
        else if (count < N - 1) put(b);
        check("random", b); check("random", 16 * (1 + (uintptr_t)(rnd() % 6000)));
        if (tn_texts.n != count) { printf("FAIL random: %lld of %d\n", (long long)tn_texts.n, count); return 1; }
    }
    tn_text_none(); count = 0;
    if (tn_texts.cap || tn_texts.n || tn_ar.text_lo || tn_ar.text_span) { puts("FAIL not empty"); return 1; }
    // no memory, at the first block and when it has to grow: every text counts as young, until the next loop
    for (int first = 0; first < 2; first++) {
        no_memory = !first;
        for (uintptr_t b = 16; b < 16 * 200; b += 16) { tn_text_put((void *)b, &recs[0]); no_memory = b > 16 * 20 || !first; }
        tn_side s;
        memset(&s, 0, sizeof s);
        for (uintptr_t x = 4; x && x < (uintptr_t)1 << 40; x *= 3) if (!TN_YOUNG_BIG((const tn_str *)x, &s)) { puts("FAIL no memory: a text counts as old"); return 1; }
        no_memory = 0;
        tn_text_none();
        if (TN_YOUNG_BIG((const tn_str *)4096, &s)) { puts("FAIL after no memory"); return 1; }
    }
    // A long temporary freed early leaves no stale address in a loop that never ends.
    tn_side loop;
    tn_side_enter(&loop);
    for (int i = 0; i < 10; i++) {
        char *mark = tn_mark();
        tn_str *s = tn_text(2 << 20);
        if (tn_texts.n != 1) { puts("FAIL temporary missing"); return 1; }
        tn_drop_text(s);
        if (tn_texts.n) { puts("FAIL temporary still in table"); return 1; }
        tn_release(mark);
    }
    tn_side_exit(&loop);
    // Exiting an empty inner arena leaves the outer table alone. Drop a live inner text only.
    tn_side inner;
    tn_side_enter(&loop);
    tn_side_enter(&inner);
    tn_side_exit(&inner);
    if (tn_bigs || tn_texts.n) { puts("FAIL empty inner loop"); return 1; }
    tn_str *outer = tn_text(2 << 20);
    outer->d[0] = 'x';
    tn_bigrec *record = tn_bigs;
    for (int i = 0; i < 2; i++) {
        tn_side_enter(&inner);
        if (i) {
            tn_text(2 << 20);
            if (tn_texts.n != 2) { puts("FAIL missing inner text"); return 1; }
        }
        tn_side_exit(&inner);
        if (tn_bigs != record || tn_texts.n != 1 || outer->d[0] != 'x') { puts("FAIL outer text"); return 1; }
    }
    tn_side_exit(&loop);
    if (tn_bigs || tn_texts.n) { puts("FAIL text after exit"); return 1; }
    // The loop of a called function replaces long texts from the loop of its caller, once or twice: the records are used again.
    static const int32_t text[] = { 0, 1 };
    for (int twice = 0; twice < 2; twice++) {
        tn_str *items[4] = { 0 };
        tn_side_enter_f(&loop);
        for (int round = 0; round < 1000; round++) {
            tn_side_round(&loop);
            tn_side_enter_ks(&inner, &loop, 1);
            char *mark = tn_mark();
            for (int i = 0; i < 4 << twice; i++) {
                tn_release(mark);
                tn_side_round(&inner);
                tn_str *s = tn_keep_new(tn_text(5000 + round % 7 * 100), &loop);
                tn_drop_in(&loop, items[i % 4], text);
                items[i % 4] = s;
            }
            tn_side_exit(&inner);
        }
        int records = 0;
        for (tn_bigrec *r = loop.bigs; r; r = r->next) records++;
        if (records > 32) { printf("FAIL loop of a function: %d records for 4 texts\n", records); return 1; }
        tn_side_exit(&loop);
        tn_drop_after(0);
    }
    puts("texts table: passed");
    return 0;
}
