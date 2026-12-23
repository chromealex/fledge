#!/bin/bash
# The prepared statements that std/postgres.c remembers, with a hash that is the same for all texts: each text must
# find its own statement, never another one. Needs cc, no server. Usage: tests/postgres_names.sh
case "$(uname -s)" in MINGW* | MSYS*) echo "SKIP postgres_names: no address sanitizer"; exit 0 ;; esac
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
cat > "$dir/test.c" <<'C'
#include PG_C
void tn_cap_net(const char *host, int32_t port, int32_t listen) {}
int32_t tn_caps_limited(void) { return 0; }
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen) { return 0; } // as in main: nothing to close
void tn_work_closed(void *p, int64_t gen) {}
void *tn_work_now(void) { return 0; }
static _Thread_local void *of_work[2];
void **tn_work_slot(int32_t which, void (*end)(void *)) { return &of_work[which]; }
int32_t tn_can_wait(void) { return 0; } // no event loop: waits hold the thread
int32_t tn_wait_fd(int64_t fd, int32_t want, int64_t ms) { return -1; }
struct tn_co *tn_sleeper_me(void) { return 0; }
int32_t tn_sleeper_sleep(struct tn_co *s, int64_t ms) { return 0; }
void tn_sleeper_wake(struct tn_co *s) {}
int64_t tn_monotonic(void) { return 0; }
int32_t tn_stopped(void) { return 0; }
int32_t tn_stoppable(void) { return 0; }
static int bad = 0;
static void is(const char *what, int64_t got, int64_t want) {
    if (got != want) { printf("FAIL %s: %lld, want %lld\n", what, (long long)got, (long long)want); bad = 1; }
}
static void *close_pool(void *p) {
    return fdg_postgres_closed(p) ? p : NULL;
}
static void *take_slot(void *p) {
    return fdg_postgres_take(p) == -2 ? p : NULL;
}
int main(void) {
    void *s = fdg_postgres_slots(2);
    void *p = fdg_postgres_slots(4);
    const char *a = "delete from a", *b = "delete from b";
    is("the hash is weak", PG_HASH(a) == PG_HASH(b), 1);
    int64_t na = fdg_postgres_number(s);
    fdg_postgres_mark(s, 0, na, a);
    is("a", fdg_postgres_find(s, 0, a), na);
    is("b is not prepared", fdg_postgres_find(s, 0, b), 0);
    is("a on the other connection", fdg_postgres_find(s, 1, a), 0);
    int64_t nb = fdg_postgres_number(s);
    is("b has another number", nb != na, 1);
    fdg_postgres_mark(s, 0, nb, b);
    is("a again", fdg_postgres_find(s, 0, a), na);
    is("b", fdg_postgres_find(s, 0, b), nb);
    is("a longer text", fdg_postgres_find(s, 0, "delete from a where x"), 0);
    char sql[32]; // the text is copied: the caller's memory may change
    for (int k = 0; k < 100; k++) { snprintf(sql, sizeof sql, "select %d", k); fdg_postgres_mark(s, 0, fdg_postgres_number(s), sql); }
    for (int k = 0; k < 100; k++) { snprintf(sql, sizeof sql, "select %d", k); is(sql, fdg_postgres_find(s, 0, sql), nb + 1 + k); }
    fdg_postgres_forget(s, 0);
    is("after a new connection", fdg_postgres_find(s, 0, a), 0);
    is("numbers are not used again", fdg_postgres_number(s), nb + 101);
    // closing the pool forgets the statements, but not those of a connection that a call is using: the call does it
    for (int64_t i = 0; i < 3; i++) is("take", fdg_postgres_take(p), i);
    fdg_postgres_hold(p, 1); // a query that still has rows
    is("no transaction", fdg_postgres_tx(p), -1);
    is("begin", fdg_postgres_tx_begin(p, 2), 1);
    fdg_postgres_give(p, 2); // a transaction between two calls keeps its connection
    is("in a transaction", fdg_postgres_tx(p), 2);
    is("of another pool", fdg_postgres_tx(s), -1);
    for (int64_t i = 0; i < 4; i++) fdg_postgres_mark(p, i, fdg_postgres_number(p), a);
    pthread_t closer;
    if (pthread_create(&closer, NULL, close_pool, p)) return 1;
    pg_lock();
    while (!pg_lookup(p)->closed) pg_wait();
    pg_unlock();
    is("closed to new calls", fdg_postgres_take(p), -2);
    is("in a call", fdg_postgres_find(p, 0, a) != 0, 1);
    for (int64_t i = 1; i < 4; i++) is("closed", fdg_postgres_find(p, i, a), 0);
    fdg_postgres_give(p, 0);
    void *result;
    if (pthread_join(closer, &result) || result != p) return 1;
    is("the call is over", fdg_postgres_find(p, 0, a), 0);
    is("already closed", fdg_postgres_closed(p), 0);
    is("drop other pool", fdg_postgres_closed(s), 1);
    for (int k = 0; k < 1000; k++) {
        void *q = fdg_postgres_slots(1);
        is("stale handle", fdg_postgres_take(p), -2);
        is("first slot", fdg_postgres_take(q), 0);
        fdg_postgres_hold(q, 0);
        is("next row", fdg_postgres_resume(q, 0), 1);
        fdg_postgres_hold(q, 0);
        pthread_t waiter;
        if (k == 0 && pthread_create(&waiter, NULL, take_slot, q)) return 1;
        is("close paused query", fdg_postgres_closed(q), 1);
        if (k == 0 && (pthread_join(waiter, &result) || result != q)) return 1;
        is("paused after close", fdg_postgres_resume(q, 0), 0);
        p = q;
    }
    is("no pool left", pg_pools == NULL, 1);
    return bad;
}
C
cc -O1 -g -w -fsanitize=address,undefined '-DPG_HASH(s)=((void)(s), (uint64_t)7)' -DPG_C="\"$here/../std/postgres.c\"" "$dir/test.c" -o "$dir/test" -lpthread || { echo "FAIL cc"; exit 1; }
"$dir/test" 2>&1 || exit 1
echo "postgres names: all passed"
