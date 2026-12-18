// C side of the standard module `postgres` (std/postgres.fdg). libpq itself is called from Fledge with
// `extern fn`; these helpers only build the C array of parameter texts. Only the C library here.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <pthread.h>
#endif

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
    unsigned char busy[];
} fdg_postgres_slots_t;

void *fdg_postgres_slots(int64_t n) {
    fdg_postgres_slots_t *s = calloc(1, sizeof *s + (size_t)n);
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
// a free connection's index (lowest first, so a single thread keeps using connection 0)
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
#ifdef _WIN32
        SleepConditionVariableSRW(&s->cond, &s->lock, INFINITE, 0);
#else
        pthread_cond_wait(&s->cond, &s->lock);
#endif
    }
}
void fdg_postgres_give(void *p, int64_t i) {
    fdg_postgres_slots_t *s = p;
#ifdef _WIN32
    AcquireSRWLockExclusive(&s->lock);
    s->busy[i] = 0;
    ReleaseSRWLockExclusive(&s->lock);
    WakeConditionVariable(&s->cond);
#else
    pthread_mutex_lock(&s->lock);
    s->busy[i] = 0;
    pthread_mutex_unlock(&s->lock);
    pthread_cond_signal(&s->cond);
#endif
}
