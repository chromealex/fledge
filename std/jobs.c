// C side of the standard module `jobs` (std/jobs.fdg): one scheduler thread runs `fn task()` later or regularly.
// Each run has its own memory and its own guard against runtime errors; see spec/concurrency.md.
#include <stdint.h>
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
#include <pthread.h>
#include <signal.h>
#endif
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

char *tn_mark(void);
void tn_release(char *m);
void tn_thread_init(void);
const char *tn_guarded(void (*f)(void *), void *arg);

// A function value that crosses to the threads here is a copy in memory of its own (src/conc.rs), freed by its
// last user.
void tn_fn_drop(void *f);

typedef struct { int64_t id, due, every; void *task; } j_job; // task: a Fledge function value fn()
static struct {
    pthread_mutex_t lock;
    pthread_cond_t changed;
    j_job **heap;             // waiting jobs: a binary heap, earliest first
    int64_t n, cap;
    int64_t next_id, running; // running: the job that runs now, or 0
    int stop_running;         // it was cancelled while it ran
    int started;
    int counts;               // the scheduler counts as a thread that can go on (tn_thread_init)
} j = { .lock = PTHREAD_MUTEX_INITIALIZER, .changed = PTHREAD_COND_INITIALIZER, .next_id = 1 };

#ifdef _WIN32
static int64_t j_now(void) {
    static LARGE_INTEGER f;
    LARGE_INTEGER c;
    if (!f.QuadPart) QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return (int64_t)((double)c.QuadPart * 1e9 / (double)f.QuadPart);
}
#else
static int64_t j_now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000000LL + t.tv_nsec; }
#endif
static void j_free(j_job *x) { tn_fn_drop(x->task); free(x); }
static int j_before(const j_job *a, const j_job *b) { return a->due < b->due || (a->due == b->due && a->id < b->id); }
static void j_up(int64_t i) {
    while (i > 0) {
        int64_t p = (i - 1) / 2;
        if (!j_before(j.heap[i], j.heap[p])) break;
        j_job *t = j.heap[i]; j.heap[i] = j.heap[p]; j.heap[p] = t;
        i = p;
    }
}
static void j_down(int64_t i) {
    for (;;) {
        int64_t l = 2 * i + 1, r = l + 1, m = i;
        if (l < j.n && j_before(j.heap[l], j.heap[m])) m = l;
        if (r < j.n && j_before(j.heap[r], j.heap[m])) m = r;
        if (m == i) break;
        j_job *t = j.heap[i]; j.heap[i] = j.heap[m]; j.heap[m] = t;
        i = m;
    }
}
// 0 when there is no memory
static int j_insert(j_job *x) {
    if (j.n == j.cap) {
        int64_t c = j.cap ? j.cap * 2 : 64;
        j_job **h = realloc(j.heap, (size_t)c * sizeof *h);
        if (!h) return 0;
        j.heap = h; j.cap = c;
    }
    j.heap[j.n++] = x;
    j_up(j.n - 1);
    return 1;
}
static j_job *j_take(int64_t i) {
    j_job *x = j.heap[i];
    j.heap[i] = j.heap[--j.n];
    if (i < j.n) { j_down(i); j_up(i); }
    return x;
}
// a function value: the code is the first word of the closure, and takes the closure
static void j_call(void *u) { ((void (*)(void *)) * (void **)u)(u); }
static void *j_loop(void *u) {
    (void)u;
    tn_thread_init();
#ifndef _WIN32
    sigset_t all;
    sigfillset(&all);
    sigdelset(&all, SIGSEGV); sigdelset(&all, SIGBUS); sigdelset(&all, SIGILL); sigdelset(&all, SIGFPE);
    pthread_sigmask(SIG_BLOCK, &all, 0);
#endif
    pthread_mutex_lock(&j.lock);
    j.counts = 1;
    pthread_cond_broadcast(&j.changed);
    for (;;) {
        if (!j.n) { pthread_cond_wait(&j.changed, &j.lock); continue; }
        int64_t now = j_now();
        j_job *x = j.heap[0];
        if (x->due > now) {
#ifdef _WIN32
            SleepConditionVariableSRW(&j.changed, &j.lock, (DWORD)((x->due - now) / 1000000 + 1), 0);
#else
            // wait on the realtime clock of the condition, for the time that is left
            struct timespec t;
            clock_gettime(CLOCK_REALTIME, &t);
            int64_t at = t.tv_sec * 1000000000LL + t.tv_nsec + (x->due - now);
            t.tv_sec = at / 1000000000LL; t.tv_nsec = at % 1000000000LL;
            pthread_cond_timedwait(&j.changed, &j.lock, &t);
#endif
            continue;
        }
        j_take(0);
        j.running = x->id;
        j.stop_running = 0;
        pthread_mutex_unlock(&j.lock);
        char *m = tn_mark();
        const char *err = tn_guarded(j_call, x->task);
        if (err) fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s,\"job\":%lld}\n", err, (long long)x->id);
        tn_release(m);
        pthread_mutex_lock(&j.lock);
        j.running = 0;
        if (x->every > 0 && !j.stop_running) {
            // the next time on the grid of the start; missed times are skipped
            int64_t n = j_now();
            x->due += x->every;
            if (x->due <= n) x->due += ((n - x->due) / x->every + 1) * x->every;
            if (!j_insert(x)) j_free(x);
        } else j_free(x);
        pthread_cond_broadcast(&j.changed);
    }
    return 0;
}
#ifdef _WIN32
static DWORD WINAPI j_loop_win(void *u) { j_loop(u); return 0; }
#endif
// Adds a job: first after `after` seconds, then every `every` seconds if that is above 0. Gives its number, or 0.
int64_t fdg_jobs_add(double after, double every, void *task) {
    j_job *x = calloc(1, sizeof *x);
    if (!x) { tn_fn_drop(task); return 0; }
    x->task = task;
    x->every = every > 0 ? (int64_t)(every * 1e9) : 0;
    if (every > 0 && x->every < 1000000) x->every = 1000000; // at most 1000 times a second
    x->due = j_now() + (after > 0 ? (int64_t)(after * 1e9) : 0);
    pthread_mutex_lock(&j.lock);
    if (!j.started) {
#ifdef _WIN32
        HANDLE t = CreateThread(0, (size_t)8 << 20, j_loop_win, 0, STACK_SIZE_PARAM_IS_A_RESERVATION, 0);
        if (!t) { pthread_mutex_unlock(&j.lock); j_free(x); return 0; }
        CloseHandle(t);
#else
        pthread_t t;
        pthread_attr_t at;
        pthread_attr_init(&at);
        pthread_attr_setstacksize(&at, (size_t)8 << 20);
        pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
        if (pthread_create(&t, &at, j_loop, 0) != 0) { pthread_mutex_unlock(&j.lock); j_free(x); return 0; }
        pthread_attr_destroy(&at);
#endif
        j.started = 1;
    }
    // else a caller that waits next for what a job sends would be told of a deadlock
    while (!j.counts) pthread_cond_wait(&j.changed, &j.lock);
    x->id = j.next_id++;
    if (!j_insert(x)) { pthread_mutex_unlock(&j.lock); j_free(x); return 0; }
    if (j.heap[0] == x) pthread_cond_broadcast(&j.changed); // the scheduler waits for an earlier time now
    pthread_mutex_unlock(&j.lock);
    return x->id;
}
// Removes a job; a run that has started finishes. 1 if it was there.
_Bool fdg_jobs_cancel(int64_t id) {
    pthread_mutex_lock(&j.lock);
    int found = 0;
    for (int64_t i = 0; i < j.n; i++)
        if (j.heap[i]->id == id) { j_free(j_take(i)); found = 1; break; }
    if (!found && id && j.running == id && !j.stop_running) j.stop_running = found = 1;
    pthread_cond_broadcast(&j.changed);
    pthread_mutex_unlock(&j.lock);
    return found;
}
// Waits until no job is left or running.
void fdg_jobs_wait(void) {
    fflush(stdout);
    pthread_mutex_lock(&j.lock);
    while (j.n || j.running) pthread_cond_wait(&j.changed, &j.lock);
    pthread_mutex_unlock(&j.lock);
}
// jobs waiting or running
int32_t fdg_jobs_count(void) {
    pthread_mutex_lock(&j.lock);
    int32_t n = (int32_t)j.n + (j.running ? 1 : 0);
    pthread_mutex_unlock(&j.lock);
    return n;
}
