// C side of the standard module `postgres` (std/postgres.fdg). libpq itself is called from Fledge with
// `extern fn`; these helpers only build the C array of parameter texts. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#include <pthread.h>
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
    pg_slot c[];
} pg_pool;

static pg_pool *pg_pools;
static uintptr_t pg_last_id;
#ifdef _WIN32
static SRWLOCK pg_mutex = SRWLOCK_INIT;
static CONDITION_VARIABLE pg_cond = CONDITION_VARIABLE_INIT;
static void pg_lock(void) { AcquireSRWLockExclusive(&pg_mutex); }
static void pg_unlock(void) { ReleaseSRWLockExclusive(&pg_mutex); }
static void pg_wait(void) { SleepConditionVariableSRW(&pg_cond, &pg_mutex, INFINITE, 0); }
static void pg_wake(void) { WakeAllConditionVariable(&pg_cond); }
static uint64_t pg_thread(void) { return (uint64_t)GetCurrentThreadId(); }
#else
static pthread_mutex_t pg_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t pg_cond = PTHREAD_COND_INITIALIZER;
static void pg_lock(void) { pthread_mutex_lock(&pg_mutex); }
static void pg_unlock(void) { pthread_mutex_unlock(&pg_mutex); }
static void pg_wait(void) { pthread_cond_wait(&pg_cond, &pg_mutex); }
static void pg_wake(void) { pthread_cond_broadcast(&pg_cond); }
static uint64_t pg_thread(void) { return (uint64_t)(uintptr_t)pthread_self(); }
#endif

static pg_pool *pg_lookup(void *id) {
    for (pg_pool *s = pg_pools; s; s = s->next)
        if (s->id == (uintptr_t)id) return s;
    return NULL;
}
int32_t tn_work_own(void (*close)(void *, int64_t), void *p, int64_t gen);
void tn_work_closed(void *p, int64_t gen);
void *tn_work_now(void);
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
// -2: closed. -1: this thread would wait for its own queries.
int64_t fdg_postgres_take(void *p) {
    pg_lock();
    for (;;) {
        pg_pool *s = pg_lookup(p);
        if (!s || s->closed) { pg_unlock(); return -2; }
        for (int64_t i = 0; i < s->n; i++)
            if (!s->c[i].busy) {
                s->c[i].busy = 1;
                s->c[i].work = tn_work_now();
                pg_unlock();
                return i;
            }
        int64_t mine = 0;
        while (mine < s->n && s->c[mine].holder == pg_thread()) mine++;
        if (mine == s->n) { pg_unlock(); return -1; }
        pg_wait();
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
// The first closer stops new calls. A paused query and a transaction on
// this thread need no waiting. Only finish libpq connections after the
// last active call has returned or paused between rows.
_Bool fdg_postgres_closed(void *p, int64_t tx) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (!s || s->closed) { pg_unlock(); return 0; }
    s->closed = 1;
    pg_wake();
    for (;;) {
        int active = 0;
        for (int64_t i = 0; i < s->n; i++) {
            pg_slot *c = &s->c[i];
            if (c->busy && !c->holder && i != tx) active = 1;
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
#endif
// The work that opened the pool is over and did not close or keep it: as postgres.close (std/postgres.fdg) does. What
// that work itself still has (a transaction a runtime error ended) is not waited for: it is over.
static void pg_close_left(void *p, int64_t gen) {
    (void)gen;
    void (*finish)(void *) = 0;
#ifdef _WIN32
    *(void **)&finish = pg_any_fn("PQfinish");
#else
    *(void **)&finish = dlsym(RTLD_DEFAULT, "PQfinish");
#endif
    if (!finish) return; // left open: no libpq loaded
    void *me = tn_work_now();
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (!s || s->closed || s->kept) { pg_unlock(); return; }
    s->closed = 1;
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
// Claim a paused connection for next or stop. A transaction already owns it.
_Bool fdg_postgres_resume(void *p, int64_t i) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    int ok = s && !s->closed && s->c[i].busy;
    if (ok) s->c[i].holder = 0;
    pg_unlock();
    return ok;
}
void fdg_postgres_hold(void *p, int64_t i) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    s->c[i].holder = pg_thread();
    if (s->closed) pg_wake();
    pg_unlock();
}
void fdg_postgres_give(void *p, int64_t i) {
    pg_lock();
    pg_pool *s = pg_lookup(p);
    if (s) {
        s->c[i].busy = 0;
        s->c[i].holder = 0;
        pg_wake();
    }
    pg_unlock();
}

// Runs prepared statement name k times on connection c, with values [i*n, i*n+n) the i-th time, all sent at once
// in pipeline mode (libpq 14 or newer; one wait for the server instead of k), each followed by a sync: the results go to out[0..k), NULL for
// one the server did not answer, and out[k] is set when c had to be connected again (its prepared statements are
// gone). 0 when pipeline mode is missing (Windows, an older libpq), and the caller runs them one by one.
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
#ifndef _WIN32
    if (!__atomic_load_n(&pq_looked, __ATOMIC_ACQUIRE)) {
        static const char *const names[] = {"PQenterPipelineMode", "PQexitPipelineMode", "PQpipelineSync",
            "PQsendQueryPrepared", "PQgetResult", "PQresultStatus", "PQclear", "PQreset"};
        void **f = (void **)&pq;
        int all = 1;
        for (size_t i = 0; i < sizeof names / sizeof *names; i++) all &= (f[i] = dlsym(RTLD_DEFAULT, names[i])) != NULL;
        pq_all = all;
        *(void **)&pq.send_sync = dlsym(RTLD_DEFAULT, "PQsendPipelineSync");
        *(void **)&pq.flush = dlsym(RTLD_DEFAULT, "PQflush");
        if (!pq.flush) pq.send_sync = NULL;
        static const char *const more[] = {"PQmakeEmptyPGresult", "PQsetResultAttrs", "PQsetvalue", "PQnfields",
            "PQntuples", "PQftype", "PQfsize", "PQfmod", "PQfformat", "PQftablecol", "PQgetlength", "PQgetisnull",
            "PQfname", "PQgetvalue", "PQftable"};
        void **g = (void **)&pq.empty;
        for (size_t i = 0; i < sizeof more / sizeof *more; i++) all &= (g[i] = dlsym(RTLD_DEFAULT, more[i])) != NULL;
        pq_all = all;
        __atomic_store_n(&pq_looked, 1, __ATOMIC_RELEASE);
    }
#endif
    return pq_all;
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
    while ((r = pq.result(c))) {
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
    // a sync after each statement: each runs on its own on the server (its own implicit transaction outside BEGIN),
    // as it would one wait at a time, so one that fails does not stop the others
    int (*sync)(void *) = pq.send_sync ? pq.send_sync : pq.sync;
    int64_t sent = 0;
    while (sent < k && pq.send(c, name, (int)n, (const char *const *)values + sent * n, NULL, NULL, 0) && sync(c) == 1)
        sent++;
    int bad = sent < k || (pq.send_sync && pq.flush(c) != 0);
    // each statement: its result, then NULL, then its sync
    for (int64_t i = 0; !bad && i < sent; i++) {
        void *r = pq.result(c);
        if (r && PG_PART(pq.status(r))) r = pq_join(c, r);
        if (!r) { bad = 1; break; }
        out[i] = r;
        while ((r = pq.result(c))) {
            int sync = pq.status(r) == 10; // PGRES_PIPELINE_SYNC
            pq.clear(r);
            if (sync) break;
        }
        if (!r) { // NULL after the result: the sync comes next
            r = pq.result(c);
            bad = !r || pq.status(r) != 10;
            if (r) pq.clear(r);
        }
    }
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
