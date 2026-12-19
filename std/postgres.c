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
typedef struct {
#ifdef _WIN32
    SRWLOCK lock;
    CONDITION_VARIABLE cond;
#else
    pthread_mutex_t lock;
    pthread_cond_t cond;
#endif
    int64_t n;
    // per connection, the hashes of the statements prepared on it (kept here, in malloc'd memory, since calls
    // run in request memory that is released after each request)
    int64_t **names;
    int64_t *count, *cap;
    // the thread whose query holds the connection until its last row, else 0
    uint64_t *holder;
    unsigned char busy[];
} fdg_postgres_slots_t;

static uint64_t pg_thread(void) {
#ifdef _WIN32
    return (uint64_t)GetCurrentThreadId();
#else
    return (uint64_t)(uintptr_t)pthread_self();
#endif
}

void *fdg_postgres_slots(int64_t n) {
    fdg_postgres_slots_t *s = calloc(1, sizeof *s + (size_t)n);
    if (!s) return 0;
    s->n = n;
    s->names = calloc((size_t)n, sizeof *s->names);
    s->count = calloc((size_t)n, sizeof *s->count);
    s->cap = calloc((size_t)n, sizeof *s->cap);
    s->holder = calloc((size_t)n, sizeof *s->holder);
    if (!s->names || !s->count || !s->cap || !s->holder) { free(s->names); free(s->count); free(s->cap); free(s->holder); free(s); return 0; }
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
            if (!s->busy[i]) {
                s->busy[i] = 1;
#ifdef _WIN32
                ReleaseSRWLockExclusive(&s->lock);
#else
                pthread_mutex_unlock(&s->lock);
#endif
                return i;
            }
        int64_t mine = 0;
        while (mine < s->n && s->holder[mine] == pg_thread()) mine++;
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
// whether connection i (taken by the caller) has prepared the statement of hash h; mark adds it; forget clears all
_Bool fdg_postgres_prepared(void *p, int64_t i, int64_t h) {
    fdg_postgres_slots_t *s = p;
    for (int64_t k = 0; k < s->count[i]; k++)
        if (s->names[i][k] == h) return 1;
    return 0;
}
void fdg_postgres_mark(void *p, int64_t i, int64_t h) {
    fdg_postgres_slots_t *s = p;
    if (s->count[i] == s->cap[i]) {
        int64_t c = s->cap[i] ? 2 * s->cap[i] : 16;
        int64_t *a = realloc(s->names[i], (size_t)c * sizeof *a);
        if (!a) return;  // not remembered: the next call prepares again and fails with the server's message
        s->names[i] = a;
        s->cap[i] = c;
    }
    s->names[i][s->count[i]++] = h;
}
void fdg_postgres_forget(void *p, int64_t i) {
    ((fdg_postgres_slots_t *)p)->count[i] = 0;
}
void fdg_postgres_hold(void *p, int64_t i) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
    s->holder[i] = pg_thread();
    ReleaseSRWLockExclusive(&s->lock);
#else
    pthread_mutex_lock(&s->lock);
    s->holder[i] = pg_thread();
    pthread_mutex_unlock(&s->lock);
#endif
}
void fdg_postgres_give(void *p, int64_t i) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
    s->busy[i] = 0;
    s->holder[i] = 0;
    ReleaseSRWLockExclusive(&s->lock);
    WakeConditionVariable(&s->cond);
#else
    pthread_mutex_lock(&s->lock);
    s->busy[i] = 0;
    s->holder[i] = 0;
    pthread_mutex_unlock(&s->lock);
    pthread_cond_signal(&s->cond);
#endif
}
