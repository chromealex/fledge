// C side of the standard module `postgres` (std/postgres.fdg). libpq itself is called from Fledge with
// `extern fn`; these helpers only build the C array of parameter texts. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#else
#include <dlfcn.h>
#include <netdb.h>
#include <pthread.h>
#include <sys/socket.h>
#include <time.h>
#ifndef RTLD_DEFAULT
#define RTLD_DEFAULT ((void *)0) // glibc defines it only with _GNU_SOURCE
#endif
#endif

// Asks libpq 17 or newer for the rows of the query in chunks of up to 256 (fewer results to make and free than one
// a row); 0 when it is older or on Windows, and the caller asks for single rows. Looked up when called, so that an
// older libpq still loads.
int32_t fdg_postgres_chunks(void *conn) {
#ifndef _WIN32
    static int (*chunks)(void *, int);
    static int looked;
    if (!__atomic_load_n(&looked, __ATOMIC_ACQUIRE)) {
        *(void **)&chunks = dlsym(RTLD_DEFAULT, "PQsetChunkedRowsMode");
        __atomic_store_n(&looked, 1, __ATOMIC_RELEASE);
    }
    if (chunks && chunks(conn, 256)) return 1;
#else
    (void)conn;
#endif
    return 0;
}

// capabilities (spec/permissions.md): the checks stop the program when something is not allowed
void tn_cap_net(const char *host, int32_t port, int32_t listen);
int32_t tn_caps_limited(void);
// Every host a connection may go to: postgresql://u@h1:5432,h2/db?host=h3, or host=h1,h2 port=5432 dbname=x.
// None named: PGHOST, else the local socket ("localhost").
static void pg_hosts(const char *s, size_t n, int32_t port) {
    for (size_t i = 0; i < n;) {
        size_t e = i;
        while (e < n && s[e] != ',') e++;
        char h[256];
        size_t k = e - i < sizeof h - 1 ? e - i : sizeof h - 1;
        memcpy(h, s + i, k); h[k] = 0;
        int32_t p = port;
        char *c = h[0] == '[' ? strchr(h, ']') : h;
        c = c ? strchr(c, ':') : 0;
        if (c) { *c = 0; p = atoi(c + 1); }
        tn_cap_net(*h && h[0] != '/' ? h : "localhost", p, 0);
        i = e + 1;
    }
}
void fdg_postgres_allow(const char *info) {
    if (!tn_caps_limited()) return;
    int32_t port = 5432;
    const char *pp = strstr(info, "port=");
    if (pp) port = atoi(pp + 5);
    int any = 0;
    const char *u = strstr(info, "://");
    if (u && (!strncmp(info, "postgres://", 11) || !strncmp(info, "postgresql://", 13))) {
        const char *a = u + 3, *e = a + strcspn(a, "/?#");
        const char *at = 0;
        for (const char *q = a; q < e; q++) if (*q == '@') at = q;
        if (at) a = at + 1;
        if (e > a) { pg_hosts(a, (size_t)(e - a), port); any = 1; }
    }
    for (const char *k = info; (k = strstr(k, "host")); k += 4) { // host=, hostaddr=
        if (k > info && k[-1] != ' ' && k[-1] != '?' && k[-1] != '&') continue;
        const char *v = k + 4;
        if (!strncmp(v, "addr", 4)) v += 4;
        while (*v == ' ') v++;
        if (*v != '=') continue;
        v++;
        while (*v == ' ') v++;
        pg_hosts(v, strcspn(v, " &#"), port);
        any = 1;
    }
    if (!any) {
        const char *env = getenv("PGHOST");
        pg_hosts(env && *env ? env : "localhost", strlen(env && *env ? env : "localhost"), port);
    }
}

void *fdg_postgres_null(void) { return 0; }
_Bool fdg_postgres_is_null(const void *p) { return p == 0; }
// n parameter texts, all NULL (SQL NULL) at first
void *fdg_postgres_params(int64_t n) { return calloc(n > 0 ? (size_t)n : 1, sizeof(char *)); }
void fdg_postgres_param(char **a, int64_t i, const char *s, int64_t n) {
    char *p = malloc((size_t)n + 1);
    if (!p) return; // stays NULL; libpq then sends NULL, and the error shows in the result
    memcpy(p, s, (size_t)n);
    p[n] = 0;
    a[i] = p;
}
void fdg_postgres_params_free(char **a, int64_t n) {
    for (int64_t i = 0; i < n; i++) free(a[i]);
    free(a);
}
// Keeps the text s of an error in to, which the query made, so that `next` stores no new text (spec/streams.md):
// its length; a longer text ends in "..."
int64_t fdg_postgres_keep(uint8_t *to, int64_t cap, const char *s) {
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
// whether nothing but spaces, semicolons and comments follows the first `;` of sql
_Bool fdg_postgres_one(const char *p) {
    p = strchr(p, ';');
    if (!p) return 1;
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r' || *p == ';') p++;
        if (p[0] == '-' && p[1] == '-') { while (*p && *p != '\n') p++; continue; }
        if (p[0] == '/' && p[1] == '*') { const char *e = strstr(p + 2, "*/"); if (!e) return 1; p = e + 2; continue; }
        return *p == 0;
    }
}

// Which connections of a pool are in use. Threads (http handlers, tasks) share a Db: each call takes a free
// connection here, waiting while all are busy, and gives it back, so no two threads use one connection at once.
typedef struct { uint64_t hash; int64_t number; char *sql; } pg_statement;
typedef struct { int64_t count, cap; pg_statement e[]; } pg_statements;
// One connection: the statements prepared on it (0: none; in malloc'd memory, since calls run in request memory
// that is released after each request); the thread whose query holds it until its last row, else 0; in use
// what libpq connects (in the Db as well: here for closing it when the work that opened the pool is over); the work
// that took it (tn_work_now)
typedef struct { pg_statements *names; uint64_t holder; unsigned char busy; void *conn, *work; } pg_slot;
// A Db can outlive close. Its handle is a number that is never reused. Waiters
// look it up again after waking, so they do not keep the pool alive.
typedef struct pg_pool {
    struct pg_pool *next;
    uintptr_t id;
    int64_t n, last;
    int closed, kept;        // kept: by postgres.keep, so the work that opened it does not close it
    struct pg_queued *first, **tail; // requests that sleep until a connection is free, in order (pg_take_asleep)
    pg_slot c[];
} pg_pool;

static pg_pool *pg_pools;
static uintptr_t pg_last_id;
#ifdef _WIN32
static SRWLOCK pg_mutex = SRWLOCK_INIT;
static CONDITION_VARIABLE pg_cond = CONDITION_VARIABLE_INIT;
static void pg_lock(void) { AcquireSRWLockExclusive(&pg_mutex); }
static void pg_unlock(void) { ReleaseSRWLockExclusive(&pg_mutex); }
static void pg_cond_wait(void) { SleepConditionVariableSRW(&pg_cond, &pg_mutex, INFINITE, 0); }
static void pg_cond_look(void) { SleepConditionVariableSRW(&pg_cond, &pg_mutex, 50, 0); } // at most 50 ms
static void pg_cond_wake(void) { WakeAllConditionVariable(&pg_cond); }
static uint64_t pg_thread(void) { return (uint64_t)GetCurrentThreadId(); }
#else
static pthread_mutex_t pg_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t pg_cond = PTHREAD_COND_INITIALIZER;
static void pg_lock(void) { pthread_mutex_lock(&pg_mutex); }
static void pg_unlock(void) { pthread_mutex_unlock(&pg_mutex); }
static void pg_cond_wait(void) { pthread_cond_wait(&pg_cond, &pg_mutex); }
static void pg_cond_look(void) { // at most 50 ms
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    if ((t.tv_nsec += 50000000) >= 1000000000) { t.tv_nsec -= 1000000000; t.tv_sec++; }
    pthread_cond_timedwait(&pg_cond, &pg_mutex, &t);
}
static void pg_cond_wake(void) { pthread_cond_broadcast(&pg_cond); }
static uint64_t pg_thread(void) { return (uint64_t)(uintptr_t)pthread_self(); }
#endif
// Work that waits for a connection: a request in a coroutine of the event loop of http sleeps and lets the other
// requests of its thread go on (tn_sleeper); other work holds its thread on pg_cond. All wait under pg_mutex for any
// change of a pool and look again.
typedef struct tn_co tn_sleeper;
tn_sleeper *tn_sleeper_me(void);
int32_t tn_sleeper_sleep(tn_sleeper *s, int64_t timeout_ms);
void tn_sleeper_wake(tn_sleeper *s);
typedef struct pg_sleeping { struct pg_sleeping *next; tn_sleeper *s; } pg_sleeping;
static pg_sleeping *pg_sleepers;
int32_t tn_stopped(void);   // this work is a task that was cancelled: its waits end, and the calls here fail
int32_t tn_stoppable(void); // it is a task
static void pg_wait(void) {
    tn_sleeper *s = tn_sleeper_me();
    if (!s) { if (tn_stoppable()) pg_cond_look(); else pg_cond_wait(); return; }
    pg_sleeping me = {pg_sleepers, s};
    pg_sleepers = &me;
    pg_unlock();
    tn_sleeper_sleep(s, -1);
    pg_lock();
    for (pg_sleeping **at = &pg_sleepers; *at; at = &(*at)->next)
        if (*at == &me) { *at = me.next; break; }
}
static void pg_wake(void) {
    pg_cond_wake();
    for (pg_sleeping *n = pg_sleepers; n; n = n->next) tn_sleeper_wake(n->s);
    pg_sleepers = NULL;
}
void *tn_work_now(void);
// who holds a paused query: the work (several share a thread in the event loop of http), else the thread
static uint64_t pg_me(void) {
    void *w = tn_work_now();
    return w ? (uint64_t)(uintptr_t)w : pg_thread();
}

// What one piece of work (a call of a handler, a task, a part of `parallel`, a job; else main) has of the pools: a
// transaction belongs to the work that began it, not to its Db, which others share, and not to its thread, which a
// request in a coroutine may change. Only the work itself uses this, so it needs no lock.
typedef struct pg_tx { struct pg_tx *next; uintptr_t pool; int64_t i; int reading; } pg_tx; // reading: a query of it has rows left
typedef struct { void *me; int64_t held; pg_tx *tx; } pg_work; // held: connections it took and did not give back
void **tn_work_slot(int32_t which, void (*end)(void *));
static void pg_work_end(void *p);
static pg_work *pg_mine(int make) {
    void **slot = tn_work_slot(1, pg_work_end);
    if (!*slot && make && (*slot = calloc(1, sizeof(pg_work)))) ((pg_work *)*slot)->me = tn_work_now();
    return *slot;
}
static void pg_took(int64_t n) {
    pg_work *w = pg_mine(n > 0);
    if (w) w->held += n;
}
// its transaction in pool p, or null
static pg_tx *pg_tx_of(void *p) {
    pg_work *w = pg_mine(0);
    pg_tx *x = w ? w->tx : NULL;
    while (x && x->pool != (uintptr_t)p) x = x->next;
    return x;
}
static void pg_tx_drop(void *p) {
    pg_work *w = pg_mine(0);
    for (pg_tx **at = w ? &w->tx : NULL, *x; at && (x = *at); at = &x->next)
        if (x->pool == (uintptr_t)p) { *at = x->next; free(x); return; }
}
// The connection of the open transaction of this work, or -1.
int64_t fdg_postgres_tx(void *p) {
    pg_tx *x = pg_tx_of(p);
    return x ? x->i : -1;
}
_Bool fdg_postgres_tx_reading(void *p) {
    pg_tx *x = pg_tx_of(p);
    return x && x->reading;
}
// The work has connection i for its transaction from now on; 0 without memory.
_Bool fdg_postgres_tx_begin(void *p, int64_t i) {
    pg_work *w = pg_mine(1);
    pg_tx *x = w ? malloc(sizeof *x) : NULL;
    if (!x) return 0;
    *x = (pg_tx){w->tx, (uintptr_t)p, i, 0};
    w->tx = x;
    return 1;
}

static pg_pool *pg_lookup(void *id) {
    for (pg_pool *s = pg_pools; s; s = s->next)
        if (s->id == (uintptr_t)id) return s;
    return NULL;
}
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen);
void tn_work_closed(void *p, int64_t gen);
static void pg_close_left(void *p, int64_t gen);
static pg_pool *pg_taken(void *p);
void *fdg_postgres_slots(int64_t n) {
    if (n <= 0 || (uint64_t)n > (SIZE_MAX - sizeof(pg_pool)) / sizeof(pg_slot)) return NULL;
    pg_pool *s = calloc(1, sizeof *s + (size_t)n * sizeof *s->c);
    if (!s) return NULL;
    s->n = n;
    pg_lock();
    if (pg_last_id == UINTPTR_MAX) { pg_unlock(); free(s); return NULL; }
    s->id = ++pg_last_id;
    s->next = pg_pools;
    pg_pools = s;
    pg_unlock();
    tn_work_own(pg_close_left, (void *)s->id, 0);
    return (void *)s->id;
}
void fdg_postgres_keep_pool(void *p) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (s) s->kept = 1;
    pg_unlock();
}
// connection i of the pool is c now
void fdg_postgres_conn_is(void *p, int64_t i, void *c) {
    pg_pool *s = pg_taken(p);
    if (s) s->c[i].conn = c;
}
// A request in the event loop of http waits for a connection in line: fdg_postgres_give hands its connection to the
// first one, so newer requests cannot take it first, and wakes only that one. Under pg_mutex; gives the connection,
// -1 when this work cannot sleep (then pg_cond), -3 when woken without one (closed): look again.
typedef struct pg_queued { struct pg_queued *next; tn_sleeper *s; int64_t got; } pg_queued;
static int64_t pg_take_asleep(pg_pool *s) {
    tn_sleeper *me = tn_sleeper_me();
    if (!me) return -1;
    pg_queued q = {NULL, me, -1};
    if (!s->first) s->tail = &s->first;
    *s->tail = &q;
    s->tail = &q.next;
    uintptr_t id = s->id;
    pg_unlock();
    tn_sleeper_sleep(me, -1);
    pg_lock();
    if (q.got >= 0) { // pg_give took it out of the line; the pool is not freed while the connection is busy
        s->c[q.got].work = tn_work_now();
        return q.got;
    }
    if ((s = pg_lookup((void *)id))) { // still in line: take it out
        pg_queued **at = &s->first;
        while (*at && *at != &q) at = &(*at)->next;
        if (*at) { *at = q.next; if (!q.next) s->tail = at; }
    }
    return -3;
}
// Under pg_mutex: wakes all that wait in line, without a connection (the pool closes).
static void pg_line_wake(pg_pool *s) {
    for (pg_queued *q = s->first, *n; q; q = n) { n = q->next; tn_sleeper_wake(q->s); }
    s->first = NULL;
    s->tail = &s->first;
}
// -2: closed. -1: this work would wait for its own queries. -4: it is cancelled.
int64_t fdg_postgres_take(void *p) {
    pg_lock();
    for (;;) {
        pg_pool *s = pg_lookup(p);
        if (!s || s->closed) { pg_unlock(); return -2; }
        if (tn_stopped()) { pg_unlock(); return -4; }
        for (int64_t i = 0; i < s->n; i++)
            if (!s->c[i].busy) {
                s->c[i].busy = 1;
                s->c[i].work = tn_work_now();
                pg_unlock();
                pg_took(1);
                return i;
            }
        int64_t mine = 0;
        while (mine < s->n && s->c[mine].holder == pg_me()) mine++;
        if (mine == s->n) { pg_unlock(); return -1; }
        int64_t got = pg_take_asleep(s);
        if (got >= 0) { pg_unlock(); pg_took(1); return got; }
        if (got == -1) pg_wait();
    }
}
// The caller has the connection. close waits for it before freeing the pool.
static pg_pool *pg_taken(void *p) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    pg_unlock();
    return s;
}
// The hash only makes the search fast: two texts with one hash are two statements. tests/postgres_names.sh
// builds this file with a PG_HASH that is the same for all texts.
#ifndef PG_HASH
#define PG_HASH(s) pg_hash(s)
#endif
static inline uint64_t pg_hash(const char *s) {
    uint64_t h = 14695981039346656037u;
    for (; *s; s++) h = (h ^ (unsigned char)*s) * 1099511628211u;
    return h;
}
// Statements of connection i, which the caller has taken. Each has a number, never used twice in a pool, and its name on the server is made of that: find gives the number of sql, or 0 when it is not prepared yet;
// number gives a new one; mark keeps it for sql; forget drops all of them.
int64_t fdg_postgres_find(void *p, int64_t i, const char *sql) {
    pg_pool *s = pg_taken(p);
    if (!s) return 0;
    const pg_statements *t = s->c[i].names;
    uint64_t h = PG_HASH(sql);
    for (int64_t k = 0; t && k < t->count; k++)
        if (t->e[k].hash == h && !strcmp(t->e[k].sql, sql)) return t->e[k].number;
    return 0;
}
int64_t fdg_postgres_number(void *p) { return __atomic_add_fetch(&pg_taken(p)->last, 1, __ATOMIC_RELAXED); }
void fdg_postgres_mark(void *p, int64_t i, int64_t number, const char *sql) {
    pg_pool *s = pg_taken(p);
    pg_statements *l = s->c[i].names;
    if (!l || l->count == l->cap) {
        int64_t c = l ? 2 * l->cap : 8;
        pg_statements *a = realloc(l, sizeof *a + (size_t)c * sizeof *a->e);
        if (!a) return; // not remembered: the next call prepares it again under a new number
        if (!l) a->count = 0;
        a->cap = c;
        s->c[i].names = l = a;
    }
    size_t n = strlen(sql) + 1;
    char *t = malloc(n);
    if (!t) return;
    memcpy(t, sql, n);
    l->e[l->count++] = (pg_statement){PG_HASH(sql), number, t};
}
static void pg_forget(pg_slot *c) {
    for (int64_t k = 0; c->names && k < c->names->count; k++) free(c->names->e[k].sql);
    free(c->names);
    c->names = NULL;
}
void fdg_postgres_forget(void *p, int64_t i) {
    pg_forget(&pg_taken(p)->c[i]);
}
// The first closer stops new calls. A paused query and a transaction between two calls
// need no waiting. Only finish libpq connections after the
// last active call has returned or paused between rows.
_Bool fdg_postgres_closed(void *p) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (!s || s->closed) { pg_unlock(); return 0; }
    s->closed = 1;
    pg_line_wake(s);
    pg_wake();
    for (;;) {
        int active = 0;
        for (int64_t i = 0; i < s->n; i++) {
            pg_slot *c = &s->c[i];
            if (c->busy && !c->holder) active = 1;
            else pg_forget(c);
        }
        if (!active) break;
        pg_wait();
    }
    pg_pool **link = &pg_pools;
    while (*link != s) link = &(*link)->next;
    *link = s->next;
    pg_unlock();
    free(s);
    pg_tx_drop(p);
    tn_work_closed(p, 0);
    return 1;
}
#ifdef _WIN32
// A function of a library the process has loaded (as dlsym(RTLD_DEFAULT) elsewhere): native.rs loads the library by
// its file name, which differs between builds of it (libsqlite3-0.dll, libpq.dll), so every loaded module is asked.
__declspec(dllimport) BOOL WINAPI K32EnumProcessModules(HANDLE, HMODULE *, DWORD, DWORD *);
static void *pg_any_fn(const char *name) {
    HMODULE m[1024];
    DWORD need = 0;
    if (!K32EnumProcessModules(GetCurrentProcess(), m, sizeof m, &need)) return 0;
    for (DWORD i = 0; i < need / sizeof *m && i < 1024; i++) {
        FARPROC f = GetProcAddress(m[i], name);
        if (f) return (void *)(uintptr_t)f;
    }
    return 0;
}
#define pg_fn(name) pg_any_fn(name)
#else
#define pg_fn(name) dlsym(RTLD_DEFAULT, name)
#endif
// The work that opened the pool is over and did not close or keep it: as postgres.close (std/postgres.fdg) does. What
// that work itself still has (a transaction a runtime error ended) is not waited for: it is over.
static void pg_close_left(void *p, int64_t gen) {
    (void)gen;
    void (*finish)(void *) = 0;
    *(void **)&finish = pg_fn("PQfinish");
    if (!finish) return; // left open: no libpq loaded
    void *me = tn_work_now();
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (!s || s->closed || s->kept) { pg_unlock(); return; }
    s->closed = 1;
    pg_line_wake(s);
    pg_wake();
    for (;;) {
        int active = 0;
        for (int64_t i = 0; i < s->n; i++) {
            pg_slot *c = &s->c[i];
            if (c->busy && !c->holder && c->work != me) active = 1;
            else pg_forget(c);
        }
        if (!active) break;
        pg_wait();
    }
    pg_pool **link = &pg_pools;
    while (*link != s) link = &(*link)->next;
    *link = s->next;
    pg_unlock();
    for (int64_t i = 0; i < s->n; i++)
        if (s->c[i].conn) finish(s->c[i].conn);
    free(s);
}
// Claim a paused connection: for next or stop of a query, or for a call in a transaction. 0: the pool is closed.
_Bool fdg_postgres_resume(void *p, int64_t i) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    int ok = s && !s->closed && s->c[i].busy;
    if (ok) s->c[i].holder = 0;
    pg_unlock();
    return ok;
}
// Under pg_mutex: connection i is free.
static void pg_free(pg_pool *s, int64_t i) {
    s->c[i].holder = 0;
    s->c[i].work = NULL; // the next one puts its own there when it wakes
    pg_queued *q = s->closed ? NULL : s->first;
    if (q) { // straight to the first in line: it stays busy
        if (!(s->first = q->next)) s->tail = &s->first;
        q->got = i;
        tn_sleeper_wake(q->s);
    } else {
        s->c[i].busy = 0;
        pg_wake();
    }
}
static void pg_pause(void *p, int64_t i) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (s) {
        s->c[i].holder = pg_me();
        if (s->closed) pg_wake();
    }
    pg_unlock();
}
// A query has rows left on connection i.
void fdg_postgres_hold(void *p, int64_t i) {
    pg_tx *x = pg_tx_of(p);
    if (x && x->i == i) x->reading = 1;
    pg_pause(p, i);
}
// A call, or a query with its last row, is over: connection i is free, unless it has the transaction of this work.
void fdg_postgres_give(void *p, int64_t i) {
    pg_tx *x = pg_tx_of(p);
    if (x && x->i == i) { x->reading = 0; pg_pause(p, i); return; }
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (s) pg_free(s, i);
    pg_unlock();
    pg_took(-1);
}
// The transaction of this work is over.
void fdg_postgres_tx_end(void *p) {
    int64_t i = fdg_postgres_tx(p);
    pg_tx_drop(p);
    if (i >= 0) fdg_postgres_give(p, i);
}
// Makes a connection that ended work left in the middle of something fit for others. This may run while a handler
// ends in the event loop of http, so it never waits for more than the answer to ROLLBACK.
static void pg_clean(void *c) {
    int (*state)(const void *) = 0, (*restart)(void *) = 0;
    void *(*exec)(void *, const char *) = 0;
    void (*clear)(void *) = 0;
    *(void **)&state = pg_fn("PQtransactionStatus");
    *(void **)&restart = pg_fn("PQresetStart");
    *(void **)&exec = pg_fn("PQexec");
    *(void **)&clear = pg_fn("PQclear");
    if (!c || !state || !restart || !exec || !clear) return;
    int st = state(c);
    if (st == 2 || st == 3) { // PQTRANS_INTRANS, PQTRANS_INERROR
        void *r = exec(c, "ROLLBACK");
        if (r) clear(r);
        st = state(c);
    }
    // PQTRANS_ACTIVE: rows are left, perhaps many. This hangs up, so the server rolls back, and only starts to connect
    // again: the next call finds the connection not ready and makes it (_ready in std/postgres.fdg).
    if (st != 0) restart(c);
}
// The work is over: what it left open (a transaction, a query with rows, a call that a runtime error ended) is ended.
static void pg_work_end(void *p) {
    pg_work *w = p;
    for (pg_tx *x = w->tx, *next; x; x = next) { next = x->next; free(x); }
    pg_lock();
    for (int found = w->held > 0; found;) {
        found = 0;
        for (pg_pool *s = pg_pools; s && !found; s = s->next)
            for (int64_t i = 0; i < s->n; i++) {
                pg_slot *c = &s->c[i];
                if (!c->busy || c->work != w->me) continue;
                if (s->closed && c->holder) continue; // who closes the pool ends it
                c->holder = 0; // as a call: a closer waits for it, so the pool stays
                void *conn = c->conn;
                pg_unlock();
                pg_clean(conn);
                pg_lock();
                pg_free(s, i);
                found = 1; // the list may have changed meanwhile
                break;
            }
    }
    pg_unlock();
    free(w);
}

// Runs prepared statement name k times on connection c, with values [i*n, i*n+n) the i-th time, all sent at once
// in pipeline mode (libpq 14 or newer; one wait for the server instead of k), each followed by a sync: the results go to out[0..k), NULL for
// one the server did not answer, and out[k] is set when c had to be connected again (its prepared statements are
// gone). 0 when pipeline mode is missing (an older libpq), and the caller runs them one by one.
// libpq, looked up when first called: the runtime is also built without it (it is linked into the program)
static struct {
    int (*enter)(void *), (*leave)(void *), (*sync)(void *);
    int (*send)(void *, const char *, int, const char *const *, const int *, const int *, int);
    void *(*result)(void *);
    int (*status)(const void *);
    void (*clear)(void *);
    void (*reset)(void *);
    int (*send_sync)(void *), (*flush)(void *); // libpq 17: a sync without writing yet
    // to join the parts of one answer (pq_join)
    void *(*empty)(void *, int);
    int (*set_attrs)(void *, int, void *), (*set_value)(void *, int, int, char *, int);
    int (*nfields)(const void *), (*ntuples)(const void *), (*ftype)(const void *, int), (*fsize)(const void *, int),
        (*fmod)(const void *, int), (*fformat)(const void *, int), (*ftablecol)(const void *, int),
        (*getlength)(const void *, int, int), (*getisnull)(const void *, int, int);
    char *(*fname)(const void *, int), *(*getvalue)(const void *, int, int);
    unsigned (*ftable)(const void *, int);
} pq;
static int pq_looked, pq_all;
static int pq_find(void) {
    if (!__atomic_load_n(&pq_looked, __ATOMIC_ACQUIRE)) {
        static const char *const names[] = {"PQenterPipelineMode", "PQexitPipelineMode", "PQpipelineSync",
            "PQsendQueryPrepared", "PQgetResult", "PQresultStatus", "PQclear", "PQreset"};
        void **f = (void **)&pq;
        int all = 1;
        for (size_t i = 0; i < sizeof names / sizeof *names; i++) all &= (f[i] = pg_fn(names[i])) != NULL;
        pq_all = all;
        *(void **)&pq.send_sync = pg_fn("PQsendPipelineSync");
        *(void **)&pq.flush = pg_fn("PQflush");
        if (!pq.flush) pq.send_sync = NULL;
        static const char *const more[] = {"PQmakeEmptyPGresult", "PQsetResultAttrs", "PQsetvalue", "PQnfields",
            "PQntuples", "PQftype", "PQfsize", "PQfmod", "PQfformat", "PQftablecol", "PQgetlength", "PQgetisnull",
            "PQfname", "PQgetvalue", "PQftable"};
        void **g = (void **)&pq.empty;
        for (size_t i = 0; i < sizeof more / sizeof *more; i++) all &= (g[i] = pg_fn(more[i])) != NULL;
        pq_all = all;
        __atomic_store_n(&pq_looked, 1, __ATOMIC_RELEASE);
    }
    return pq_all;
}
// Waiting for the server without the thread: in a coroutine of the event loop of http (tn_can_wait), a call sends with
// the connection non-blocking and waits for its socket with tn_wait_fd, so that the other requests of the thread go on
// meanwhile. Elsewhere libpq waits as before.
enum { PA_READ = 1, PA_WRITE = 2 }; // TN_WAIT_READ, TN_WAIT_WRITE
int32_t tn_wait_fd(int64_t fd, int32_t want, int64_t timeout_ms);
int32_t tn_can_wait(void);
static struct {
    int (*nonblocking)(void *, int), (*socket)(const void *), (*consume)(void *), (*busy)(void *);
    int (*send_query)(void *, const char *), (*send_prepare)(void *, const char *, const char *, int, const void *);
    void *(*connect_start)(const char *);
    int (*connect_poll)(void *), (*reset_start)(void *), (*reset_poll)(void *), (*status_of)(const void *);
    void *(*conninfo)(void *);
    void (*conninfo_free)(void *);
    void *(*conninfo_parse)(const char *, char **);
    void *(*connect_start_params)(const char *const *, const char *const *, int);
    void (*freemem)(void *);
} pa;
static int pa_looked, pa_all;
static int pa_find(void) {
    if (!__atomic_load_n(&pa_looked, __ATOMIC_ACQUIRE)) {
        static const char *const names[] = {"PQsetnonblocking", "PQsocket", "PQconsumeInput", "PQisBusy", "PQsendQuery",
            "PQsendPrepare", "PQconnectStart", "PQconnectPoll", "PQresetStart", "PQresetPoll", "PQstatus", "PQconninfo", "PQconninfoFree",
            "PQconninfoParse", "PQconnectStartParams", "PQfreemem"};
        void **f = (void **)&pa;
        int all = pq_find() && pq.flush;
        for (size_t i = 0; i < sizeof names / sizeof *names; i++) all &= (f[i] = pg_fn(names[i])) != NULL;
        pa_all = all;
        __atomic_store_n(&pa_looked, 1, __ATOMIC_RELEASE);
    }
    return pa_all;
}
// whether calls on this connection should wait without the thread now
_Bool fdg_postgres_can_wait(void) { return (tn_can_wait() || tn_stoppable()) && pa_find(); }
_Bool fdg_postgres_stopped(void) { return tn_stopped(); }
// A cancelled task leaves a query whose answer it does not wait for: the server is asked to stop it, from a thread of its
// own as that takes a connection, and this connection ends here, so that nobody gets the rest of the answer. PQstatus is
// then CONNECTION_BAD, and the next one who takes it from the pool connects again. The server rolls back what was open.
static struct { void *(*get)(void *); int (*cancel)(void *, char *, int); void (*free)(void *); } pa_c;
#ifdef _WIN32
static DWORD WINAPI pa_cancel(void *k) {
#else
static void *pa_cancel(void *k) {
#endif
    char err[256];
    pa_c.cancel(k, err, sizeof err);
    pa_c.free(k);
    return 0;
}
void fdg_postgres_abandon(void *c) {
    if (!c || !pa_find() || pa.status_of(c) != 0) return;
    pg_lock();
    if (!pa_c.free) {
        *(void **)&pa_c.get = pg_fn("PQgetCancel");
        *(void **)&pa_c.cancel = pg_fn("PQcancel");
        *(void **)&pa_c.free = pg_fn("PQfreeCancel");
    }
    pg_unlock();
    void *k = pa_c.get && pa_c.cancel && pa_c.free ? pa_c.get(c) : NULL;
#ifdef _WIN32
    HANDLE t = k ? CreateThread(NULL, 0, pa_cancel, k, 0, NULL) : NULL;
    if (t) CloseHandle(t); else if (k) pa_c.free(k);
    int (WINAPI *end)(uintptr_t, int) = (int (WINAPI *)(uintptr_t, int))(uintptr_t)GetProcAddress(GetModuleHandleA("ws2_32.dll"), "shutdown");
    if (end) end((uintptr_t)pa.socket(c), 2);
#else
    pthread_t t;
    if (k && pthread_create(&t, NULL, pa_cancel, k) == 0) pthread_detach(t); else if (k) pa_c.free(k);
    shutdown(pa.socket(c), SHUT_RDWR);
#endif
    for (int i = 0; i < 100000 && pa.status_of(c) == 0 && pa.consume(c); i++) {} // what came before, then its end
}
// Until all that was sent has gone out (the connection is non-blocking); 0 when the connection broke.
static int pa_flush(void *c) {
    for (;;) {
        int r = pq.flush(c);
        if (r <= 0) return r == 0;
        int got = tn_wait_fd(pa.socket(c), PA_READ | PA_WRITE, -1);
        if (got < 0 && tn_stopped()) fdg_postgres_abandon(c);
        if (got < 0) return 0;
        if (got & PA_READ && !pa.consume(c)) return 0; // the server may answer before it read all (libpq's advice)
    }
}
// PQgetResult, waiting without the thread where it can.
static void *pq_res(void *c) {
    if (fdg_postgres_can_wait()) {
        int fd = pa.socket(c);
        while (pa.busy(c))
            if (tn_wait_fd(fd, PA_READ, -1) < 0 || !pa.consume(c)) { // PQgetResult then gives the error
                if (tn_stopped()) fdg_postgres_abandon(c);
                break;
            }
    }
    return pq.result(c);
}
void *fdg_postgres_get_result(void *c) { return pq_res(c); }
// As PQexec does after the query went: the last result (an error one stays), NULL when there is none.
static void *pa_finish(void *c, int sent) {
    void *last = NULL, *r;
    if (sent) sent = pa_flush(c);
    pa.nonblocking(c, 0);
    if (!sent) return pq.empty(c, 7); // PGRES_FATAL_ERROR, with the message of the connection
    while ((r = pq_res(c))) {
        int st = pq.status(r);
        if (last && pq.status(last) == 7) { pq.clear(r); continue; }
        if (last) pq.clear(last);
        last = r;
        if (st == 3 || st == 4 || st == 8) break; // COPY: as PQexec, give it now
    }
    return last;
}
// PQconnectdb and PQreset that wait without the thread (a server that does not answer holds up only this request);
// only where fdg_postgres_can_wait. The host name is still looked up with the thread held.
// connect_timeout of the connection string, which PQconnectdb keeps (at least 2 s, as libpq), in ms; -1: none
static int64_t pa_timeout(void *c) {
    typedef struct { char *keyword, *envvar, *compiled, *val, *label, *dispchar; int dispsize; } opt;
    opt *o = pa.conninfo(c), *all = o;
    int64_t ms = -1;
    for (; o && o->keyword; o++)
        if (!strcmp(o->keyword, "connect_timeout") && o->val && atoi(o->val) > 0) ms = (atoi(o->val) < 2 ? 2 : atoi(o->val)) * 1000LL;
    if (all) pa.conninfo_free(all);
    return ms;
}
int64_t tn_monotonic(void);
// 0 when the time of connect_timeout ran out (the connection is not made; PQstatus says CONNECTION_BAD)
static int pa_connecting(void *c, int (*poll_)(void *)) {
    int64_t ms = pa_timeout(c), end = ms < 0 ? 0 : tn_monotonic() + ms * 1000000;
    int st = 2; // PGRES_POLLING_WRITING: how libpq says to start
    while (st == 1 || st == 2) { // READING, WRITING; then FAILED (0) or OK (3)
        int64_t left = ms < 0 ? -1 : (end - tn_monotonic()) / 1000000;
        if (ms >= 0 && left <= 0) return 0;
        int got = tn_wait_fd(pa.socket(c), st == 1 ? PA_READ : PA_WRITE, left);
        if (got < 0) return 1; // PQstatus tells
        if (got == 0) return 0;
        st = poll_(c);
    }
    return 1;
}

// ---- the address of the server, found without the thread ----
// libpq looks up the name of the server (getaddrinfo) inside PQconnectStart, which holds the thread of the event loop
// as long as DNS takes. So a connection made in a coroutine looks the names up first in a thread of its own, sleeping
// meanwhile (at most connect_timeout), and gives libpq each address as hostaddr, with host as it was (for TLS and
// passwords): host=a,a hostaddr=10.0.0.1,10.0.0.2. A name that is not found is left to libpq, which then says why. Not
// looked up: socket folders, addresses in numbers, a hostaddr or service that the info already has.
typedef struct { char *keyword, *envvar, *compiled, *val, *label, *dispchar; int dispsize; } pa_opt;
typedef struct pa_look {
    int refs, done;      // under pg_lock: 2 at first (the thread and the waiter), freed by the last
    tn_sleeper *who;     // who sleeps on it, woken under pg_lock
    int n;               // names
    char **name, **addr; // addr[i]: "a1,a2" for name i, or NULL: not found
} pa_look;
static void pa_look_free(pa_look *l) {
    for (int i = 0; i < l->n; i++) free(l->name[i]), free(l->addr[i]);
    free(l->name), free(l->addr), free(l);
}
#ifdef _WIN32
// from ws2_32.dll when first used: a program that only uses postgres does not link it
static int(WSAAPI *pa_gai)(const char *, const char *, const struct addrinfo *, struct addrinfo **);
static void(WSAAPI *pa_fai)(struct addrinfo *);
static int(WSAAPI *pa_gni)(const struct sockaddr *, socklen_t, char *, DWORD, char *, DWORD, int);
static int pa_ws(void) {
    static int ok = -1;
    if (ok < 0) {
        HMODULE m = LoadLibraryA("ws2_32.dll");
        WSADATA d;
        int(WSAAPI * start)(WORD, LPWSADATA) = m ? (void *)GetProcAddress(m, "WSAStartup") : 0;
        *(void **)&pa_gai = m ? (void *)GetProcAddress(m, "getaddrinfo") : 0;
        *(void **)&pa_fai = m ? (void *)GetProcAddress(m, "freeaddrinfo") : 0;
        *(void **)&pa_gni = m ? (void *)GetProcAddress(m, "getnameinfo") : 0;
        ok = start && pa_gai && pa_fai && pa_gni && start(MAKEWORD(2, 2), &d) == 0;
    }
    return ok;
}
#else
#define pa_gai getaddrinfo
#define pa_fai freeaddrinfo
#define pa_gni getnameinfo
static int pa_ws(void) { return 1; }
#endif
// the addresses of name as text, joined with ','; NULL if not found
static char *pa_addrs(const char *name) {
    struct addrinfo hints = {0}, *ai = 0;
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    if (!pa_ws() || pa_gai(name, NULL, &hints, &ai) != 0) return NULL;
    size_t len = 0, cap = 64;
    char *out = malloc(cap);
    for (struct addrinfo *a = ai; a && out; a = a->ai_next) {
        char t[64];
        if (pa_gni(a->ai_addr, (socklen_t)a->ai_addrlen, t, sizeof t, NULL, 0, NI_NUMERICHOST) != 0) continue;
        size_t k = strlen(t);
        if (len + k + 2 > cap) {
            char *more = realloc(out, cap = (len + k + 2) * 2);
            if (!more) { free(out); out = NULL; break; }
            out = more;
        }
        if (len) out[len++] = ',';
        memcpy(out + len, t, k + 1);
        len += k;
    }
    pa_fai(ai);
    if (out && !len) { free(out); out = NULL; }
    return out;
}
static void pa_look_run(pa_look *l) {
    const char *slow = getenv("FLEDGE_TEST_DNS_DELAY_MS"); // tests/data/postgres_threads.fdg: DNS that takes this long
    if (slow && atoi(slow) > 0) {
#ifdef _WIN32
        Sleep((DWORD)atoi(slow));
#else
        struct timespec t = {atoi(slow) / 1000, (long)(atoi(slow) % 1000) * 1000000};
        nanosleep(&t, NULL);
#endif
    }
    for (int i = 0; i < l->n; i++) l->addr[i] = pa_addrs(l->name[i]);
    pg_lock();
    l->done = 1;
    if (l->who) tn_sleeper_wake(l->who);
    int last = --l->refs == 0;
    pg_unlock();
    if (last) pa_look_free(l);
}
#ifdef _WIN32
static DWORD WINAPI pa_look_thread(void *a) { pa_look_run(a); return 0; }
static int pa_look_start(pa_look *l) {
    HANDLE h = CreateThread(NULL, 256 << 10, pa_look_thread, l, 0, NULL);
    if (h) CloseHandle(h);
    return h != NULL;
}
#else
static void *pa_look_thread(void *a) { pa_look_run(a); return NULL; }
static int pa_look_start(pa_look *l) {
    pthread_t t;
    pthread_attr_t at;
    pthread_attr_init(&at);
    pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&at, 256 << 10);
    int r = pthread_create(&t, &at, pa_look_thread, l);
    pthread_attr_destroy(&at);
    return r == 0;
}
#endif
// a part of a list of libpq ("a,b,c"): its i-th entry as a new text, or the only one for all
static char *pa_part(const char *list, int i) {
    int k = 0;
    const char *p = list;
    for (; k < i && (p = strchr(p, ',')); k++) p++;
    if (k < i || !p) {
        if (!strchr(list, ',')) p = list; // one for all, as libpq does with one port
        else return NULL;
    }
    size_t n = strcspn(p, ",");
    char *t = malloc(n + 1);
    if (t) memcpy(t, p, n), t[n] = 0;
    return t;
}
static int pa_count(const char *list) {
    int n = 1;
    for (const char *p = list; (p = strchr(p, ',')); p++) n++;
    return n;
}
// whether libpq would look name up: not empty, not a socket folder, not an address in numbers
static int pa_named(const char *name) {
    if (!*name || name[0] == '/' || name[0] == '@') return 0;
#ifdef _WIN32
    if (name[0] && name[1] == ':') return 0; // C:\folder
#endif
    if (strchr(name, ':')) return 0; // IPv6; a name has no ':'
    for (const char *p = name; *p; p++)
        if ((*p < '0' || *p > '9') && *p != '.') return 1;
    return 0; // IPv4
}
int64_t tn_monotonic(void);
static int64_t pa_timeout_of(pa_opt *o) {
    for (; o && o->keyword; o++)
        if (!strcmp(o->keyword, "connect_timeout") && o->val && atoi(o->val) > 0) return (atoi(o->val) < 2 ? 2 : atoi(o->val)) * 1000LL;
    return -1;
}
static char *pa_join(char *a, const char *b) { // a + "," + b, a freed
    size_t n = a ? strlen(a) : 0, k = strlen(b);
    char *t = realloc(a, n + k + 2);
    if (!t) { free(a); return NULL; }
    if (n) t[n++] = ',';
    memcpy(t + n, b, k + 1);
    return t;
}
// PQconnectStart(info), with the names of the servers looked up first in a thread of its own; (void *)2 when that took
// longer than connect_timeout or the task was cancelled
static void *pa_start(const char *info) {
    char *err = NULL;
    pa_opt *all = pa.conninfo_parse(info, &err), *host = 0, *port = 0;
    if (err) pa.freemem(err);
    if (!all) return pa.connect_start(info); // libpq says what is wrong with it
    const char *hosts = NULL;
    int other = 0; // hostaddr or service: left to libpq
    for (pa_opt *o = all; o->keyword; o++) {
        if (!strcmp(o->keyword, "host")) host = o;
        else if (!strcmp(o->keyword, "port")) port = o;
        else if ((!strcmp(o->keyword, "hostaddr") || !strcmp(o->keyword, "service")) && o->val && *o->val) other = 1;
    }
    hosts = host && host->val && *host->val ? host->val : getenv("PGHOST");
    const char *ports = port && port->val && *port->val ? port->val : getenv("PGPORT");
    pa_look *l = NULL;
    int n = hosts && !other ? pa_count(hosts) : 0, named = 0;
    if (n) {
        l = calloc(1, sizeof *l);
        if (l) l->name = calloc(n, sizeof *l->name), l->addr = calloc(n, sizeof *l->addr), l->n = n, l->refs = 2;
        for (int i = 0; l && l->name && l->addr && i < n; i++) {
            char *h = pa_part(hosts, i);
            if (h && pa_named(h)) named = 1;
            l->name[i] = h;
        }
    }
    if (!named || !l || !l->name || !l->addr) { // nothing to look up
        if (l) l->n = l->name && l->addr ? n : 0, pa_look_free(l);
        pa.conninfo_free(all);
        return pa.connect_start(info);
    }
    for (int i = 0; i < n; i++) // the names alone, that are looked up
        if (l->name[i] && !pa_named(l->name[i])) free(l->name[i]), l->name[i] = NULL;
    // the thread looks up l->name[i] that are set; it skips NULL ones
    int64_t ms = pa_timeout_of(all), end = ms < 0 ? 0 : tn_monotonic() + ms * 1000000;
    int done = 0;
    if (pa_look_start(l)) {
        pg_lock();
        while (!l->done) {
            int64_t left = ms < 0 ? -1 : (end - tn_monotonic()) / 1000000;
            if (ms >= 0 && left <= 0) break;
            tn_sleeper *s = tn_sleeper_me();
            if (!s) { // a task, or not in a coroutine after all: wait here
                if (tn_stopped()) break;
                pg_unlock();
#ifdef _WIN32
                Sleep(1);
#else
                struct timespec t = {0, 1000000};
                nanosleep(&t, NULL);
#endif
                pg_lock();
                continue;
            }
            l->who = s;
            pg_unlock();
            tn_sleeper_sleep(s, left);
            pg_lock();
            l->who = NULL;
        }
        done = l->done;
        int last = --l->refs == 0;
        pg_unlock();
        if (!done) {
            if (last) pa_look_free(l);
            pa.conninfo_free(all);
            return (void *)2;
        }
    } else { // no thread: as libpq would
        for (int i = 0; i < n; i++) if (l->name[i]) l->addr[i] = pa_addrs(l->name[i]);
        l->refs = 0;
    }
    // host, hostaddr and port again: one entry for each address of a name
    char *h2 = NULL, *a2 = NULL, *p2 = NULL;
    int bad = 0;
    for (int i = 0; i < n && !bad; i++) {
        char *h = pa_part(hosts, i), *p = ports ? pa_part(ports, i) : NULL;
        const char *addrs = l->addr[i];
        if (!h || (ports && !p)) bad = 1;
        else if (l->name[i] && !addrs) bad = 2; // not found: libpq looks again and says so
        else if (!addrs) { // as it was
            h2 = pa_join(h2, h), a2 = pa_join(a2, ""), p2 = pa_join(p2, p ? p : "");
        } else {
            for (const char *x = addrs; x;) {
                size_t k = strcspn(x, ",");
                char one[64];
                if (k >= sizeof one) { bad = 1; break; }
                memcpy(one, x, k), one[k] = 0;
                h2 = pa_join(h2, h), a2 = pa_join(a2, one), p2 = pa_join(p2, p ? p : "");
                x = x[k] ? x + k + 1 : NULL;
            }
        }
        if (!h2 || !a2 || !p2) bad = 1;
        free(h), free(p);
    }
    pa_look_free(l); // both are done with it
    void *c;
    if (bad) {
        c = pa.connect_start(info);
    } else {
        int k = 0;
        for (pa_opt *o = all; o->keyword; o++) k++;
        const char **kw = calloc(k + 4, sizeof *kw), **val = calloc(k + 4, sizeof *val);
        int j = 0;
        for (pa_opt *o = all; kw && val && o->keyword; o++) {
            if (!strcmp(o->keyword, "host") || !strcmp(o->keyword, "hostaddr") || !strcmp(o->keyword, "port")) continue;
            if (o->val) kw[j] = o->keyword, val[j++] = o->val;
        }
        if (kw && val) {
            kw[j] = "host", val[j++] = h2;
            kw[j] = "hostaddr", val[j++] = a2;
            kw[j] = "port", val[j++] = p2;
            c = pa.connect_start_params(kw, val, 0);
        } else {
            c = pa.connect_start(info);
        }
        free(kw), free(val);
    }
    free(h2), free(a2), free(p2);
    pa.conninfo_free(all);
    return c;
}

void *fdg_postgres_connect(const char *info) {
    void *c = pa_start(info);
    if (c == (void *)2) return c; // see fdg_postgres_unnamed
    if (c && pa.status_of(c) != 1 && !pa_connecting(c, pa.connect_poll)) { // not CONNECTION_BAD; then the time ran out
        void (*finish)(void *) = 0;
        *(void **)&finish = pg_fn("PQfinish");
        if (finish) finish(c);
        return (void *)1; // see fdg_postgres_late
    }
    return c;
}
void fdg_postgres_reset(void *c) {
    if (pa.reset_start(c)) pa_connecting(c, pa.reset_poll); // the time ran out: not CONNECTION_OK, so it fails
}
// whether fdg_postgres_connect gave up after connect_timeout: waiting for the server, or for the lookup of its name
_Bool fdg_postgres_late(void *c) { return c == (void *)1; }
_Bool fdg_postgres_unnamed(void *c) { return c == (void *)2; }
// PQexec, PQexecPrepared and PQprepare that wait without the thread; only where fdg_postgres_can_wait.
void *fdg_postgres_exec(void *c, const char *sql) {
    pa.nonblocking(c, 1);
    return pa_finish(c, pa.send_query(c, sql));
}
void *fdg_postgres_exec_prepared(void *c, const char *name, int32_t n, const char *const *values) {
    pa.nonblocking(c, 1);
    return pa_finish(c, pq.send(c, name, n, values, NULL, NULL, 0));
}
void *fdg_postgres_prepare(void *c, const char *name, const char *sql) {
    pa.nonblocking(c, 1);
    return pa_finish(c, pa.send_prepare(c, name, sql, 0, NULL));
}

// libpq keeps the chunked-rows mode of a query of postgres.query (std/postgres.fdg) for the first statement of a
// pipeline that follows on the connection (libpq 17): its rows then come in parts, PGRES_TUPLES_CHUNK (12) or
// PGRES_SINGLE_TUPLE (9), and a last PGRES_TUPLES_OK without rows. pq_join reads the rest of the answer whose part
// is first and gives one PGRES_TUPLES_OK (2) with all rows, or the answer's error; NULL when out of memory.
#define PG_PART(st) ((st) == 12 || (st) == 9)
typedef struct { char *name; unsigned tableid; int columnid, format; unsigned typid; int typlen, atttypmod; } pg_att;
static void *pq_join(void *c, void *first) {
    void *parts[64], *end = NULL, *r;
    int n = 0, lost = 0;
    parts[n++] = first;
    while ((r = pq_res(c))) {
        if (PG_PART(pq.status(r)) && n < 64) { parts[n++] = r; continue; }
        if (PG_PART(pq.status(r))) { lost = 1; pq.clear(r); continue; }
        if (end) pq.clear(end);
        end = r;
        break;
    }
    // the NULL after the answer is read by the caller
    void *out = NULL;
    if (end && pq.status(end) != 2) { out = end; end = NULL; } // an error after some rows: the error
    else if (!lost) {
        int nf = pq.nfields(first);
        pg_att *a = calloc(nf > 0 ? (size_t)nf : 1, sizeof *a);
        out = a ? pq.empty(c, 2) : NULL;
        for (int j = 0; a && j < nf; j++)
            a[j] = (pg_att){pq.fname(first, j), pq.ftable(first, j), pq.ftablecol(first, j), pq.fformat(first, j),
                            (unsigned)pq.ftype(first, j), pq.fsize(first, j), pq.fmod(first, j)};
        if (out && !pq.set_attrs(out, nf, a)) { pq.clear(out); out = NULL; }
        int row = 0;
        for (int k = 0; out && k < n; k++)
            for (int i = 0; out && i < pq.ntuples(parts[k]); i++, row++)
                for (int j = 0; j < nf; j++) {
                    int null = pq.getisnull(parts[k], i, j);
                    if (!pq.set_value(out, row, j, null ? NULL : pq.getvalue(parts[k], i, j),
                                      null ? -1 : pq.getlength(parts[k], i, j))) { pq.clear(out); out = NULL; break; }
                }
        free(a);
    }
    for (int k = 0; k < n; k++) pq.clear(parts[k]);
    if (end) pq.clear(end);
    return out;
}

int32_t fdg_postgres_batch(void *c, const char *name, char **values, int64_t n, int64_t k, void **out) {
#ifndef _WIN32
    if (!pq_find() || pq.enter(c) != 1) return 0;
    int nb = fdg_postgres_can_wait();
    if (nb) pa.nonblocking(c, 1);
    // a sync after each statement: each runs on its own on the server (its own implicit transaction outside BEGIN),
    // as it would one wait at a time, so one that fails does not stop the others
    int (*sync)(void *) = pq.send_sync ? pq.send_sync : pq.sync;
    int64_t sent = 0;
    while (sent < k && pq.send(c, name, (int)n, (const char *const *)values + sent * n, NULL, NULL, 0) && sync(c) == 1)
        sent++;
    int bad = sent < k || (nb ? !pa_flush(c) : pq.send_sync && pq.flush(c) != 0);
    // each statement: its result, then NULL, then its sync
    for (int64_t i = 0; !bad && i < sent; i++) {
        void *r = pq_res(c);
        if (r && PG_PART(pq.status(r))) r = pq_join(c, r);
        if (!r) { bad = 1; break; }
        out[i] = r;
        while ((r = pq_res(c))) {
            int sync = pq.status(r) == 10; // PGRES_PIPELINE_SYNC
            pq.clear(r);
            if (sync) break;
        }
        if (!r) { // NULL after the result: the sync comes next
            r = pq_res(c);
            bad = !r || pq.status(r) != 10;
            if (r) pq.clear(r);
        }
    }
    if (nb) pa.nonblocking(c, 0);
    if (bad || pq.leave(c) != 1) {
        pq.reset(c);
        out[k] = (void *)1;
    }
    return 1;
#else
    (void)c; (void)name; (void)values; (void)n; (void)k; (void)out;
    return 0;
#endif
}
void *fdg_postgres_result(void **b, int64_t i) { return b[i]; }
_Bool fdg_postgres_was_reset(void **b, int64_t k) { return b[k] != NULL; }
// clears results [from, k) of a batch and frees its list
void fdg_postgres_results_free(void **b, int64_t from, int64_t k) {
#ifndef _WIN32
    for (int64_t i = from; i < k; i++) if (b[i]) pq.clear(b[i]);
#else
    (void)from; (void)k; // no batches there
#endif
    free(b);
}
