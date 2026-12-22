// C side of the standard module `sqlite` (std/sqlite.fdg). SQLite itself is called from Fledge with `extern fn`;
// these helpers only handle C memory and pointers. Only the C library here.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE // RTLD_DEFAULT, which older glibc hides
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#ifndef pthread_mutex_lock // as in src/runtime.c, which defines them when it comes before
#define pthread_mutex_t SRWLOCK
#define pthread_cond_t CONDITION_VARIABLE
#define PTHREAD_MUTEX_INITIALIZER SRWLOCK_INIT
#define PTHREAD_COND_INITIALIZER CONDITION_VARIABLE_INIT
#define pthread_mutex_lock AcquireSRWLockExclusive
#define pthread_mutex_unlock ReleaseSRWLockExclusive
#define pthread_cond_wait(c, m) SleepConditionVariableSRW((c), (m), INFINITE, 0)
#define pthread_cond_signal WakeConditionVariable
#define pthread_cond_broadcast WakeAllConditionVariable
#endif
#else
#include <dlfcn.h>
#include <pthread.h>
#endif

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_path(const char *path, int32_t how);
int32_t tn_caps_limited(void);
_Bool fdg_sqlite_limited(void) { return tn_caps_limited() != 0; }
// sqlite.open's file must be one the program may read and write; ":memory:", "" (a temporary database) and
// file: names with mode=memory touch no file of the program
void fdg_sqlite_allow(const char *path) {
    if (!*path || !strcmp(path, ":memory:") || (!strncmp(path, "file:", 5) && strstr(path, "mode=memory"))) return;
    char buf[4096];
    if (!strncmp(path, "file:", 5)) { // file:data.db?mode=ro, file:///abs/data.db
        const char *p = path + 5;
        if (!strncmp(p, "///", 3)) p += 2;
        else if (!strncmp(p, "//localhost/", 12)) p += 11;
        snprintf(buf, sizeof buf, "%.*s", (int)strcspn(p, "?#"), p);
        path = buf;
    }
    tn_cap_path(path, 0);
    tn_cap_path(path, 1);
}

void *fdg_sqlite_null(void) { return 0; }
_Bool fdg_sqlite_is_null(const void *p) { return p == 0; }
// SQLITE_TRANSIENT: SQLite copies the bound text at once
void *fdg_sqlite_transient(void) { return (void *)(intptr_t)-1; }
// A zero-terminated copy of sql that stays valid until it is freed, so that the tail of prepare points into it.
void *fdg_sqlite_dup(const char *s, int64_t n) {
    char *p = malloc((size_t)n + 1);
    if (p) { memcpy(p, s, (size_t)n); p[n] = 0; }
    return p;
}
// whether nothing but spaces, semicolons and comments is left at p
_Bool fdg_sqlite_blank(const char *p) {
    if (!p) return 1;
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r' || *p == ';') p++;
        if (p[0] == '-' && p[1] == '-') { while (*p && *p != '\n') p++; continue; }
        if (p[0] == '/' && p[1] == '*') { const char *e = strstr(p + 2, "*/"); if (!e) return 1; p = e + 2; continue; }
        return *p == 0;
    }
}
void fdg_sqlite_copy(uint8_t *to, const void *from, int64_t n) { if (n > 0) memcpy(to, from, (size_t)n); }

// Keeps the text s of an error in to, which the query made, so that `next` stores no new text (spec/streams.md):
// its length; a longer text ends in "..."
int64_t fdg_sqlite_keep(uint8_t *to, int64_t cap, const char *s) {
    int64_t n = (int64_t)strlen(s);
    if (n > cap) {
        n = cap - 3;
        while (n > 0 && ((unsigned char)s[n] & 0xc0) == 0x80) n--; // no half of a UTF-8 letter
        memcpy(to + n, "...", 3);
        memcpy(to, s, (size_t)n);
        return n + 3;
    }
    memcpy(to, s, (size_t)n);
    return n;
}

// ---------- prepared statements of a database by SQL text ----------
// Kept here and not in a Fledge map of the Db, so that sqlite.run and sqlite.rows store nothing into the Db and a
// loop of them frees its texts each round. Up to SQ_KEEP statements; then the oldest makes room.
#define SQ_KEEP 200
typedef struct { uint64_t h; char *sql; size_t n; void *st; } sq_ent;
typedef struct { sq_ent e[SQ_KEEP]; int n; int last; } sq_cache;

static uint64_t sq_hash(const char *s, size_t n) {
    uint64_t h = 1469598103934665603ull;
    for (size_t i = 0; i < n; i++) { h ^= (uint8_t)s[i]; h *= 1099511628211ull; }
    return h;
}
static int sq_find(sq_cache *c, const char *s, size_t n, uint64_t h) {
    if (c->last < c->n && c->e[c->last].h == h && c->e[c->last].n == n && !memcmp(c->e[c->last].sql, s, n)) return c->last;
    for (int i = 0; i < c->n; i++)
        if (c->e[i].h == h && c->e[i].n == n && !memcmp(c->e[i].sql, s, n)) return c->last = i;
    return -1;
}
static void *sq_remove(sq_cache *c, int i) {
    void *st = c->e[i].st;
    free(c->e[i].sql);
    memmove(c->e + i, c->e + i + 1, sizeof *c->e * (size_t)(c->n - i - 1));
    c->n--;
    c->last = 0;
    return st;
}
// the statement of sql, or 0
void *fdg_sqlite_cache_get(void *p, const char *s, int64_t n) {
    sq_cache *c = p;
    int i = c ? sq_find(c, s, (size_t)n, sq_hash(s, (size_t)n)) : -1;
    return i < 0 ? 0 : c->e[i].st;
}
// takes the statement of sql out of the cache: 0 if it is not there
void *fdg_sqlite_cache_take(void *p, const char *s, int64_t n) {
    sq_cache *c = p;
    int i = c ? sq_find(c, s, (size_t)n, sq_hash(s, (size_t)n)) : -1;
    return i < 0 ? 0 : sq_remove(c, i);
}
// keeps st for sql; returns a statement to finalize (an old one that made room, or st when sql has one or no
// memory), or 0
void *fdg_sqlite_cache_put(void *p, const char *s, int64_t n, void *st) {
    sq_cache *c = p;
    uint64_t h = sq_hash(s, (size_t)n);
    if (!c || sq_find(c, s, (size_t)n, h) >= 0) return st;
    char *k = malloc((size_t)n + 1);
    if (!k) return st;
    memcpy(k, s, (size_t)n);
    void *old = c->n == SQ_KEEP ? sq_remove(c, 0) : 0;
    c->e[c->n++] = (sq_ent){h, k, (size_t)n, st};
    return old;
}
// the statement with number i, or 0 after the last
void *fdg_sqlite_cache_at(void *p, int32_t i) {
    sq_cache *c = p;
    return c && i < c->n ? c->e[i].st : 0;
}
// What a call that ended well with the one statement sql can have changed, as each question to SQLite takes its mutex:
// 0 anything, 1 neither the transaction nor the last rowid, 2 the last rowid.
int32_t fdg_sqlite_changes(const char *s, int64_t n) {
    static const char *const w[] = {"select", "update", "delete", "insert"};
    while (n && (*s == ' ' || *s == '\t' || *s == '\n' || *s == '\r')) { s++; n--; }
    for (int i = 0; n > 6 && i < 4; i++) {
        int k = 0;
        while (k < 6 && (s[k] | 32) == w[i][k]) k++;
        if (k == 6 && (s[6] == ' ' || s[6] == '\t' || s[6] == '\n' || s[6] == '\r')) return i < 3 ? 1 : 2;
    }
    return 0;
}
// takes any statement out: 0 when the cache is empty
void *fdg_sqlite_cache_pop(void *p) {
    sq_cache *c = p;
    return c && c->n ? sq_remove(c, c->n - 1) : 0;
}

// ---------- one database for all threads ----------
// A Db holds a pointer to a sq_db and `gen`, the number of that use of it. So a Db is plain data: every thread may
// have a copy, and a copy of one that was closed is known. A closed sq_db is used again for the next database and
// never freed.
// All threads share the one connection, as PRAGMAs, temporary tables and ":memory:" belong to it. One piece of work
// (a call of a handler, a task, a part of `parallel`; main) uses it at a time: from enter to leave, and from BEGIN to
// COMMIT or ROLLBACK, so transactions never mix.
typedef struct sq_db {
    pthread_mutex_t mu;
    pthread_cond_t free;       // the owner gave it back, or it was closed
    void *h;                   // the sqlite3 *, 0 when closed
    sq_cache *cache;
    int64_t gen;
    struct sq_use *owner;
    struct sq_waiter *first, **end; // who waits, in order of arrival; under mu. end: 0 before the first one
    int64_t turns;             // how often it was given back while others waited; under mu
    int hungry;                // one has waited for long: now only the first in the line may take it; changed under mu
    int waiting, left;         // left: work ended in the middle of something, which must be rolled back
    int64_t row_of;            // number of the sq_use that the last rowid in SQLite belongs to
    struct sq_use *row_in;     // the sq_use with `ask` set, or 0; under mu
    int64_t kept;              // the gen that sqlite.keep was given: not closed when the work that opened it is over
    struct sq_db *next;        // closed ones
} sq_db;
// what one piece of work has to do with one database
typedef struct sq_waiter { struct sq_waiter *next; int64_t start; } sq_waiter;
typedef struct sq_use { struct sq_use *next; sq_db *d; int64_t gen, id, row; int calls, tx;
    int ask;                   // the last rowid is not in `row` but still in SQLite; under mu, or by the owner
} sq_use;
static pthread_mutex_t sq_mu = PTHREAD_MUTEX_INITIALIZER;
static sq_db *sq_closed;
static int64_t sq_ids;
// the place of this module in the record of the running work; `end` gets what is there when the work is over
void **tn_work_slot(int32_t which, void (*end)(void *));
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen);
void tn_work_closed(void *p, int64_t gen);

// waits on cv until the time `until` (see sq_ms) at most; 0 when that time is over
int64_t tn_monotonic(void); // the clock of the runtime, in nanoseconds
static int64_t sq_ms(void) { return tn_monotonic() / 1000000; }
static int sq_wait(pthread_cond_t *cv, pthread_mutex_t *mu, int64_t until) {
    int64_t left = until - sq_ms();
    if (left <= 0) return 0;
#ifdef _WIN32
    SleepConditionVariableSRW(cv, mu, (DWORD)left, 0);
#else
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    int64_t ns = t.tv_nsec + left % 1000 * 1000000;
    t.tv_sec += left / 1000 + ns / 1000000000;
    t.tv_nsec = ns % 1000000000;
    pthread_cond_timedwait(cv, mu, &t);
#endif
    return 1;
}
static void sq_init(pthread_mutex_t *mu, pthread_cond_t *cv) {
#ifdef _WIN32
    InitializeSRWLock(mu); InitializeConditionVariable(cv);
#else
    pthread_mutex_init(mu, 0); pthread_cond_init(cv, 0);
#endif
}
// a function of the library, to end what finished work left open; 0: not found, then the next user does it
#ifdef _WIN32
// A function of a library the process has loaded (as dlsym(RTLD_DEFAULT) elsewhere): native.rs loads the library by
// its file name, which differs between builds of it (libsqlite3-0.dll, libpq.dll), so every loaded module is asked.
__declspec(dllimport) BOOL WINAPI K32EnumProcessModules(HANDLE, HMODULE *, DWORD, DWORD *);
static void *sq_fn(const char *name) {
    HMODULE m[1024];
    DWORD need = 0;
    if (!K32EnumProcessModules(GetCurrentProcess(), m, sizeof m, &need)) return 0;
    for (DWORD i = 0; i < need / sizeof *m && i < 1024; i++) {
        FARPROC f = GetProcAddress(m[i], name);
        if (f) return (void *)(uintptr_t)f;
    }
    return 0;
}
#else
static void *sq_fn(const char *name) { return dlsym(RTLD_DEFAULT, name); }
#endif

// who has it now; others may try to take it meanwhile
static sq_use *sq_owner(sq_db *d) { return __atomic_load_n(&d->owner, __ATOMIC_RELAXED); }
// The owner is taken and given back with one atomic step, as a mutex is many times slower on macOS. Who finds it taken
// counts itself in `waiting` before it tries again, and the owner looks at `waiting` after it gave the database back:
// so one of them sees the other, and nobody sleeps on. The rest of sq_db belongs to the owner, but for what is under mu.
// Who comes may take it before those that wait, as a change of threads costs more than a short call. Once one has waited
// SQ_HUNGRY ms, `hungry` sends everybody to the end of the line.
#define SQ_HUNGRY 100
static int sq_take(sq_db *d, sq_use *u) {
    sq_use *none = 0;
    return __atomic_compare_exchange_n(&d->owner, &none, u, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
}
static void sq_release(sq_db *d, sq_use *u, int closed) {
    u->calls = u->tx = 0;
    __atomic_store_n(&d->owner, 0, __ATOMIC_SEQ_CST);
    if (!__atomic_load_n(&d->waiting, __ATOMIC_SEQ_CST)) return;
    pthread_mutex_lock(&d->mu);
    d->turns++;
    if (closed || d->hungry) pthread_cond_broadcast(&d->free);
    else pthread_cond_signal(&d->free);
    pthread_mutex_unlock(&d->mu);
}
// The work is over: what it left open is rolled back, now if possible, else before the next use.
static void sq_end(void *p) {
    for (sq_use *u = p, *next; u; u = next) {
        next = u->next;
        sq_db *d = u->d;
        if (sq_owner(d) == u) {
            int (*exec)(void *, const char *, void *, void *, void *) = 0;
            *(void **)&exec = sq_fn("sqlite3_exec");
            if (exec) exec(d->h, "ROLLBACK", 0, 0, 0);
            d->left = 1;
            sq_release(d, u, 0);
        }
        pthread_mutex_lock(&d->mu);
        if (d->row_in == u) d->row_in = 0;
        pthread_mutex_unlock(&d->mu);
        free(u);
    }
}
static sq_use *sq_used(sq_db *d, int64_t gen, int make) {
    void **slot = tn_work_slot(0, sq_end);
    sq_use *u = *slot;
    while (u && u->d != d) u = u->next;
    if (!u && make) {
        if (!(u = calloc(1, sizeof *u))) return 0;
        u->d = d;
        u->next = *slot;
        *slot = u;
    }
    if (u && u->gen != gen && u->calls + u->tx == 0) {
        u->gen = gen; u->row = 0; u->ask = 0;
        u->id = __atomic_add_fetch(&sq_ids, 1, __ATOMIC_RELAXED);
    }
    return u;
}
int32_t fdg_sqlite_enter(void *p, int64_t gen, int64_t ms);
void *fdg_sqlite_cache_pop(void *p);
void fdg_sqlite_db_free(void *p);
void fdg_sqlite_late(_Bool on);
// The work that opened the database is over and did not close or keep it: as sqlite.close (std/sqlite.fdg) does.
static void sq_close_left(void *p, int64_t gen) {
    sq_db *d = p;
    if (__atomic_load_n(&d->kept, __ATOMIC_ACQUIRE) == gen) return;
    int (*finalize)(void *) = 0, (*close)(void *) = 0;
    *(void **)&finalize = sq_fn("sqlite3_finalize");
    *(void **)&close = sq_fn("sqlite3_close_v2");
    if (!finalize || !close) return; // left open: no library loaded
    if (fdg_sqlite_enter(d, gen, 1000000000000) == 2) return; // closed already, perhaps open again as another one
    for (void *st; (st = fdg_sqlite_cache_pop(d->cache));) finalize(st);
    fdg_sqlite_late(1);
    close(d->h);
    fdg_sqlite_late(0);
    fdg_sqlite_db_free(d);
}
// Keeps the open connection h; 0 without memory.
void *fdg_sqlite_db_new(void *h) {
    void *c = calloc(1, sizeof(sq_cache));
    if (!c) return 0;
    pthread_mutex_lock(&sq_mu);
    sq_db *d = sq_closed;
    if (d) sq_closed = d->next;
    pthread_mutex_unlock(&sq_mu);
    if (!d) {
        if (!(d = calloc(1, sizeof *d))) { free(c); return 0; }
        sq_init(&d->mu, &d->free);
        d->gen = 1;
    }
    d->next = 0; d->h = h; d->cache = c; d->left = 0; d->row_of = 0; // nobody has a Db with the present gen yet
    d->kept = 0;
    tn_work_own(sq_close_left, d, d->gen);
    return d;
}
// sqlite.keep: the work that opened it does not close it when it is over
void fdg_sqlite_db_keep(void *p, int64_t gen) { __atomic_store_n(&((sq_db *)p)->kept, gen, __ATOMIC_RELEASE); }
int64_t fdg_sqlite_db_gen(void *p) {
    return __atomic_load_n(&((sq_db *)p)->gen, __ATOMIC_ACQUIRE);
}
// Takes the database for this work, for one call. 0: done; 1: done, but what other work left open must be rolled back
// first; 2: it is closed; 3: the same other work has had it for `ms`; 4: done, but a runtime error ended the last call of this work.
int32_t fdg_sqlite_enter(void *p, int64_t gen, int64_t ms) {
    sq_db *d = p;
    sq_use *u = d ? sq_used(d, gen, 1) : 0;
    if (!u) return 2;
    if (sq_owner(d) != u && (__atomic_load_n(&d->hungry, __ATOMIC_RELAXED) || !sq_take(d, u))) {
        int64_t start = sq_ms(), now = start, until = start + ms, turns;
        int got = 0;
        sq_waiter me = { 0, start };
        pthread_mutex_lock(&d->mu);
        __atomic_add_fetch(&d->waiting, 1, __ATOMIC_SEQ_CST);
        if (!d->first) d->end = &d->first;
        *d->end = &me;
        d->end = &me.next;
        turns = d->turns;
        while (__atomic_load_n(&d->gen, __ATOMIC_ACQUIRE) == gen) {
            if (now - start >= SQ_HUNGRY && !d->hungry) {
                __atomic_store_n(&d->hungry, 1, __ATOMIC_RELAXED);
                pthread_cond_broadcast(&d->free); // who was woken before this may not take it any more
            }
            if ((!d->hungry || d->first == &me) && (got = sq_take(d, u))) break;
            if (turns != d->turns) { turns = d->turns; until = now + ms; } // another one has it now
            if (now >= until) break;
            int64_t look = start + SQ_HUNGRY;
            sq_wait(&d->free, &d->mu, now < look && look < until ? look : until);
            now = sq_ms();
        }
        sq_waiter **at = &d->first;
        while (*at != &me) at = &(*at)->next;
        *at = me.next;
        if (!me.next) d->end = at;
        __atomic_store_n(&d->hungry, d->first && now - d->first->start >= SQ_HUNGRY, __ATOMIC_RELAXED);
        __atomic_sub_fetch(&d->waiting, 1, __ATOMIC_SEQ_CST);
        // a wake-up that this work does not use may have been for another one
        if (!got && !__atomic_load_n(&d->owner, __ATOMIC_SEQ_CST)) pthread_cond_broadcast(&d->free);
        pthread_mutex_unlock(&d->mu);
        if (!got) return __atomic_load_n(&d->gen, __ATOMIC_ACQUIRE) == gen ? 3 : 2;
    }
    if (__atomic_load_n(&d->gen, __ATOMIC_ACQUIRE) != gen || !d->h) { // closed, and perhaps open again as another database
        if (!u->calls && !u->tx) sq_release(d, u, 0);
        return 2;
    }
    int r = d->left ? 1 : u->calls ? 4 : 0;
    u->calls = 1;
    d->left = 0;
    return r;
}
// Between enter and leave nobody else reads or writes the rest, so these need no lock.
void *fdg_sqlite_handle(void *p) { return ((sq_db *)p)->h; }
void *fdg_sqlite_cache(void *p) { return ((sq_db *)p)->cache; }
// SQLite has one rowid of the last INSERT for the connection: whether it is that of other work
_Bool fdg_sqlite_row_other(void *p) { return ((sq_db *)p)->row_of != sq_owner(p)->id; }
// Then: `now` is the one in SQLite, for the work that did not ask yet; the result is the one to set for this work.
int64_t fdg_sqlite_row(void *p, int64_t now) {
    sq_db *d = p;
    pthread_mutex_lock(&d->mu);
    if (d->row_in) { d->row_in->row = now; d->row_in->ask = 0; d->row_in = 0; }
    pthread_mutex_unlock(&d->mu);
    d->row_of = sq_owner(d)->id;
    return sq_owner(d)->row;
}
// Ends the call. tx: SQLite is in a transaction, so this work keeps the database. row: of the last INSERT
void fdg_sqlite_leave(void *p, _Bool tx, int64_t row) {
    sq_db *d = p;
    sq_use *u = sq_owner(d);
    u->row = row;
    if (u->ask) {
        pthread_mutex_lock(&d->mu);
        u->ask = 0; d->row_in = 0;
        pthread_mutex_unlock(&d->mu);
    }
    u->tx = tx;
    u->calls = 0;
    if (tx) return;
    sq_release(d, u, 0);
}
// The same after a call that cannot change them: each question to SQLite takes its mutex.
void fdg_sqlite_leave_row(void *p) {
    sq_use *u = sq_owner(p);
    u->calls = 0;
    if (!u->tx) sq_release(p, u, 0);
}
// The same after an INSERT: its rowid stays in SQLite until last_id asks for it or other work comes.
void fdg_sqlite_leave_insert(void *p) {
    sq_db *d = p;
    sq_use *u = sq_owner(d);
    if (!u->ask) {
        pthread_mutex_lock(&d->mu);
        u->ask = 1; d->row_in = u;
        pthread_mutex_unlock(&d->mu);
    }
    fdg_sqlite_leave_row(p);
}
// the last rowid of this work; the smallest long: ask SQLite, between enter and leave
int64_t fdg_sqlite_last(void *p, int64_t gen) {
    sq_db *d = p;
    sq_use *u = d ? sq_used(d, gen, 0) : 0;
    if (!u || u->gen != gen || __atomic_load_n(&d->gen, __ATOMIC_ACQUIRE) != gen) return 0; // nothing added, or closed
    pthread_mutex_lock(&d->mu);
    int64_t row = u->ask ? INT64_MIN : u->row;
    pthread_mutex_unlock(&d->mu);
    return row;
}
// Closes it, inside a call: no Db with the present `gen` can be used any more.
void fdg_sqlite_db_free(void *p) {
    sq_db *d = p;
    tn_work_closed(d, d->gen);
    free(d->cache);
    d->h = 0; d->cache = 0;
    pthread_mutex_lock(&d->mu);
    if (d->row_in) d->row_in->ask = 0; // its row is 0 from now on
    d->row_in = 0;
    pthread_mutex_unlock(&d->mu);
    __atomic_store_n(&d->gen, d->gen + 1, __ATOMIC_RELEASE);
    sq_release(d, sq_owner(d), 1);
    pthread_mutex_lock(&sq_mu);
    d->next = sq_closed;
    sq_closed = d;
    pthread_mutex_unlock(&sq_mu);
}

// The running queries of sqlite.query, for the same reason with a number `gen`: copies of a Rows share one query.
typedef struct sq_rows { void *st; int64_t gen; struct sq_rows *next; } sq_rows;
static sq_rows *sq_ended;
void *fdg_sqlite_rows_new(void *st) {
    pthread_mutex_lock(&sq_mu);
    sq_rows *r = sq_ended;
    if (r) sq_ended = r->next;
    else if ((r = calloc(1, sizeof *r))) r->gen = 1;
    if (r) __atomic_store_n(&r->st, st, __ATOMIC_RELEASE);
    pthread_mutex_unlock(&sq_mu);
    return r;
}
int64_t fdg_sqlite_rows_gen(void *p) {
    pthread_mutex_lock(&sq_mu);
    int64_t g = ((sq_rows *)p)->gen;
    pthread_mutex_unlock(&sq_mu);
    return g;
}
// the statement of a query, or 0 when it has ended; end: ends it
void *fdg_sqlite_rows_st(void *p, int64_t gen, _Bool end) {
    sq_rows *r = p;
    if (!end) { // without the lock: for a row, between enter and leave, only this thread can end the query
        void *st = __atomic_load_n(&r->st, __ATOMIC_ACQUIRE);
        return __atomic_load_n(&r->gen, __ATOMIC_ACQUIRE) == gen ? st : 0;
    }
    pthread_mutex_lock(&sq_mu);
    void *st = r->gen == gen ? r->st : 0;
    if (st) { __atomic_store_n(&r->gen, gen + 1, __ATOMIC_RELEASE); __atomic_store_n(&r->st, 0, __ATOMIC_RELEASE); r->next = sq_ended; sq_ended = r; }
    pthread_mutex_unlock(&sq_mu);
    return st;
}
// for statements of a closed database, which no sq_db guards any more
static pthread_mutex_t sq_late = PTHREAD_MUTEX_INITIALIZER;
void fdg_sqlite_late(_Bool on) { if (on) pthread_mutex_lock(&sq_late); else pthread_mutex_unlock(&sq_late); }
