// C side of the standard module `postgres` (std/postgres.fdg). libpq itself is called from Fledge with
// `extern fn`; these helpers only build the C array of parameter texts. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <pthread.h>
#endif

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
typedef struct { pg_statements *names; uint64_t holder; unsigned char busy; } pg_slot;
typedef struct {
#ifdef _WIN32
    SRWLOCK lock;
    CONDITION_VARIABLE cond;
#else
    pthread_mutex_t lock;
    pthread_cond_t cond;
#endif
    int64_t n, last;        // last: the number of the last statement, of all connections
    int32_t closed;
    pg_slot c[];
} fdg_postgres_slots_t;

static uint64_t pg_thread(void) {
#ifdef _WIN32
    return (uint64_t)GetCurrentThreadId();
#else
    return (uint64_t)(uintptr_t)pthread_self();
#endif
}

void *fdg_postgres_slots(int64_t n) {
    fdg_postgres_slots_t *s = calloc(1, sizeof *s + (size_t)n * sizeof *s->c);
    if (!s) return 0;
    s->n = n;
#ifdef _WIN32
    InitializeSRWLock(&s->lock);
    InitializeConditionVariable(&s->cond);
#else
    pthread_mutex_init(&s->lock, 0);
    pthread_cond_init(&s->cond, 0);
#endif
    return s;
}
// a free connection's index (lowest first, so a single thread keeps using connection 0); -1 when queries of this
// thread hold all of them, since it would wait for itself
int64_t fdg_postgres_take(void *p) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
#else
    pthread_mutex_lock(&s->lock);
#endif
    for (;;) {
        for (int64_t i = 0; i < s->n; i++)
            if (!s->c[i].busy) {
                s->c[i].busy = 1;
#ifdef _WIN32
                ReleaseSRWLockExclusive(&s->lock);
#else
                pthread_mutex_unlock(&s->lock);
#endif
                return i;
            }
        int64_t mine = 0;
        while (mine < s->n && s->c[mine].holder == pg_thread()) mine++;
        if (mine == s->n) {
#ifdef _WIN32
            ReleaseSRWLockExclusive(&s->lock);
#else
            pthread_mutex_unlock(&s->lock);
#endif
            return -1;
        }
#ifdef _WIN32
        SleepConditionVariableSRW(&s->cond, &s->lock, INFINITE, 0);
#else
        pthread_cond_wait(&s->cond, &s->lock);
#endif
    }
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
    fdg_postgres_slots_t *s = p;
    const pg_statements *t = s->c[i].names;
    uint64_t h = PG_HASH(sql);
    for (int64_t k = 0; t && k < t->count; k++)
        if (t->e[k].hash == h && !strcmp(t->e[k].sql, sql)) return t->e[k].number;
    return 0;
}
int64_t fdg_postgres_number(void *p) { return __atomic_add_fetch(&((fdg_postgres_slots_t *)p)->last, 1, __ATOMIC_RELAXED); }
void fdg_postgres_mark(void *p, int64_t i, int64_t number, const char *sql) {
    fdg_postgres_slots_t *s = p;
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
void fdg_postgres_forget(void *p, int64_t i) {
    pg_slot *c = &((fdg_postgres_slots_t *)p)->c[i];
    for (int64_t k = 0; c->names && k < c->names->count; k++) free(c->names->e[k].sql);
    free(c->names);
    c->names = 0;
}
// The pool is closed; tx: the connection of its open transaction, or -1. Forgets the statements of all connections;
// those of one that another thread is using in a call go when that call gives it back. The pool itself stays, as
// copies of the Db and open queries still have it.
void fdg_postgres_closed(void *p, int64_t tx) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
#else
    pthread_mutex_lock(&s->lock);
#endif
    s->closed = 1;
    for (int64_t i = 0; i < s->n; i++)
        if (!s->c[i].busy || s->c[i].holder || i == tx) fdg_postgres_forget(s, i);
#ifdef _WIN32
    ReleaseSRWLockExclusive(&s->lock);
#else
    pthread_mutex_unlock(&s->lock);
#endif
}
void fdg_postgres_hold(void *p, int64_t i) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
    s->c[i].holder = pg_thread();
    ReleaseSRWLockExclusive(&s->lock);
#else
    pthread_mutex_lock(&s->lock);
    s->c[i].holder = pg_thread();
    pthread_mutex_unlock(&s->lock);
#endif
}
void fdg_postgres_give(void *p, int64_t i) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
    if (s->closed) fdg_postgres_forget(s, i);
    s->c[i].busy = 0;
    s->c[i].holder = 0;
    ReleaseSRWLockExclusive(&s->lock);
    WakeConditionVariable(&s->cond);
#else
    pthread_mutex_lock(&s->lock);
    if (s->closed) fdg_postgres_forget(s, i);
    s->c[i].busy = 0;
    s->c[i].holder = 0;
    pthread_mutex_unlock(&s->lock);
    pthread_cond_signal(&s->cond);
#endif
}
