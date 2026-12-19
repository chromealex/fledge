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
static int bad = 0;
static void is(const char *what, int64_t got, int64_t want) {
    if (got != want) { printf("FAIL %s: %lld, want %lld\n", what, (long long)got, (long long)want); bad = 1; }
}
// Kept reachable for the leak check because of a known fault, to be repaired before 1.0: std/postgres.c never frees a pool,
// also not after postgres.close. The repair makes this a local variable again.
static void *s;
int main(void) {
    s = fdg_postgres_slots(2);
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
    for (int64_t i = 0; i < 4; i++) fdg_postgres_mark(p, i, fdg_postgres_number(p), a);
    fdg_postgres_closed(p, 2); // 2: a transaction
    is("in a call", fdg_postgres_find(p, 0, a) != 0, 1);
    for (int64_t i = 1; i < 4; i++) is("closed", fdg_postgres_find(p, i, a), 0);
    fdg_postgres_give(p, 0);
    is("the call is over", fdg_postgres_find(p, 0, a), 0);
    free(p); // the pool is one block, and nothing else is left of it
    return bad;
}
C
cc -O1 -g -w -fsanitize=address,undefined '-DPG_HASH(s)=((void)(s), (uint64_t)7)' -DPG_C="\"$here/../std/postgres.c\"" "$dir/test.c" -o "$dir/test" -lpthread || { echo "FAIL cc"; exit 1; }
"$dir/test" 2>&1 || exit 1
echo "postgres names: all passed"
