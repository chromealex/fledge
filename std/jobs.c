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
#include <string.h>
#include <time.h>

char *tn_mark(void);
void tn_release(char *m);
void tn_thread_new(void);
void tn_thread_lost(void);
void tn_thread_init(void);
const char *tn_guarded(void (*f)(void *), void *arg);

// A function value that crosses to the threads here is a copy in memory of its own (src/conc.rs), freed by its
// last user.
void tn_fn_drop(void *f);

// A job. state, atomic: J_WAIT waiting; J_CANCEL cancelled before it ran or (`every`) after a run, freed where it
// lies when the scheduler comes to it; J_RUN running; J_STOP cancelled while it runs; J_DONE ran.
enum { J_WAIT, J_CANCEL, J_RUN, J_STOP, J_DONE };
typedef struct j_job { int64_t id, due, every; void *task; struct j_job *next; int state; } j_job; // task: a Fledge function value fn()
typedef struct { int64_t due; j_job *x; } j_slot;
// Waiting jobs lie in runs: each run holds the jobs added between two looks of the scheduler, sorted by time. The
// runs form a binary heap by their first job, so the earliest job of all is the first of the first run. A heap of
// runs stays small where a heap of jobs would be large (a million timers), and a run is read in order.
typedef struct { int64_t due; j_job *x; j_slot *s; int64_t at, n; } j_run; // due, x: of s[at]
#define J_BATCH 256
static struct {
    pthread_mutex_t lock;
    pthread_cond_t changed;
    j_run *runs;              // under the lock
    int64_t nruns, cap;
    int64_t waiting;          // jobs in the runs that are not cancelled
    j_job *batch[J_BATCH];    // jobs that were due, out of the runs: the scheduler runs them one by one without the lock
    int nbatch;               // under the lock; only the scheduler changes it
    int waiters;              // threads in fdg_jobs_wait
    int started;              // atomic
    int64_t next_id;          // atomic
    j_job *inbox;             // atomic: jobs added since, newest first; whoever holds the lock moves them to a run
    int64_t wake_at;          // atomic: when the scheduler wakes, INT64_MAX for never, 0 while it is awake
} j = { .lock = PTHREAD_MUTEX_INITIALIZER, .changed = PTHREAD_COND_INITIALIZER, .next_id = 1 };

int64_t tn_monotonic(void); // the clock of the runtime, in nanoseconds
static void j_free(j_job *x) { if (x->task) tn_fn_drop(x->task); free(x); }
static int j_before(int64_t da, const j_job *a, int64_t db, const j_job *b) { return da < db || (da == db && a->id < b->id); }
static int j_run_before(const j_run *a, const j_run *b) { return j_before(a->due, a->x, b->due, b->x); }
static void j_up(int64_t i) {
    j_run t = j.runs[i];
    while (i > 0) {
        int64_t p = (i - 1) / 2;
        if (!j_run_before(&t, &j.runs[p])) break;
        j.runs[i] = j.runs[p];
        i = p;
    }
    j.runs[i] = t;
}
static void j_down(int64_t i) {
    j_run t = j.runs[i];
    for (;;) {
        int64_t l = 2 * i + 1, m = l;
        if (l >= j.nruns) break;
        if (l + 1 < j.nruns && j_run_before(&j.runs[l + 1], &j.runs[l])) m = l + 1;
        if (!j_run_before(&j.runs[m], &t)) break;
        j.runs[i] = j.runs[m];
        i = m;
    }
    j.runs[i] = t;
}
// sorts s[0..n) by time, then by number (the order they were added in), with t as room of n slots; gives the one
// of the two that holds the result
static j_slot *j_sort(j_slot *s, j_slot *t, int64_t n) {
    for (int64_t i = 1; i < n; i++) { // runs of 16 by insertion
        j_slot v = s[i];
        int64_t k = i;
        for (; k > 0 && k % 16 && j_before(v.due, v.x, s[k - 1].due, s[k - 1].x); k--) s[k] = s[k - 1];
        s[k] = v;
    }
    for (int64_t w = 16; w < n; w *= 2) { // then merges
        for (int64_t lo = 0; lo < n; lo += 2 * w) {
            int64_t mid = lo + w < n ? lo + w : n, hi = lo + 2 * w < n ? lo + 2 * w : n, a = lo, b = mid, o = lo;
            while (a < mid && b < hi) t[o++] = j_before(s[b].due, s[b].x, s[a].due, s[a].x) ? s[b++] : s[a++];
            while (a < mid) t[o++] = s[a++];
            while (b < hi) t[o++] = s[b++];
        }
        j_slot *x = s; s = t; t = x;
    }
    return s;
}
// adds a run of the n jobs of list l (linked by next); the caller holds the lock. 0 when there is no memory
static int j_add_run(j_job *l, int64_t n) {
    if (j.nruns == j.cap) {
        int64_t c = j.cap ? j.cap * 2 : 64;
        j_run *r = realloc(j.runs, (size_t)c * sizeof *r);
        if (!r) return 0;
        j.runs = r; j.cap = c;
    }
    j_slot *s = malloc((size_t)n * sizeof *s), *t = n > 16 ? malloc((size_t)n * sizeof *t) : 0;
    if (!s || (n > 16 && !t)) { free(s); free(t); return 0; }
    int64_t k = 0;
    for (j_job *x = l; x; x = x->next) s[k++] = (j_slot){ x->due, x };
    if (j_sort(s, t, n) == t) { j_slot *x = s; s = t; t = x; }
    free(t);
    j.runs[j.nruns++] = (j_run){ s[0].due, s[0].x, s, 0, n };
    j_up(j.nruns - 1);
    j.waiting += n;
    return 1;
}
// the first waiting job, or 0; cancelled ones on the way are freed
static j_job *j_first(void) {
    while (j.nruns) {
        j_run *r = &j.runs[0];
        if (__atomic_load_n(&r->x->state, __ATOMIC_SEQ_CST) != J_CANCEL) return r->x;
        j_free(r->x);
        if (++r->at == r->n) { free(r->s); j.runs[0] = j.runs[--j.nruns]; }
        else { r->due = r->s[r->at].due; r->x = r->s[r->at].x; }
        if (j.nruns) j_down(0);
    }
    return 0;
}
// takes the first job, which j_first gave
static j_job *j_take_first(void) {
    j_run *r = &j.runs[0];
    j_job *x = r->x;
    if (++r->at == r->n) { free(r->s); j.runs[0] = j.runs[--j.nruns]; }
    else { r->due = r->s[r->at].due; r->x = r->s[r->at].x; }
    if (j.nruns) j_down(0);
    j.waiting--;
    return x;
}
// moves the added jobs to a run; the caller holds the lock
static void j_drain(void) {
    if (!__atomic_load_n(&j.inbox, __ATOMIC_SEQ_CST)) return;
    j_job *l = __atomic_exchange_n(&j.inbox, (j_job *)0, __ATOMIC_SEQ_CST);
    int64_t n = 0;
    for (j_job *x = l; x; x = x->next) n++;
    if (!j_add_run(l, n))
        for (j_job *x = l, *nx; x; x = nx) { nx = x->next; j_free(x); }
}
// a function value: the code is the first word of the closure, and takes the closure
static void j_call(void *u) { ((void (*)(void *)) * (void **)u)(u); }
static void j_run_job(j_job *x) {
    int s = J_WAIT;
    if (!__atomic_compare_exchange_n(&x->state, &s, J_RUN, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST)) return; // cancelled
    char *m = tn_mark();
    const char *err = tn_guarded(j_call, x->task);
    if (err) fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s,\"job\":%lld}\n", err, (long long)x->id);
    tn_release(m);
    s = J_RUN;
    __atomic_compare_exchange_n(&x->state, &s, J_DONE, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST); // or it stays J_STOP
}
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
    for (;;) {
        j_drain();
        int64_t now = tn_monotonic();
        j_job *first = j_first();
        if (!first || j.runs[0].due > now) {
            if (!first && j.waiters) pthread_cond_broadcast(&j.changed);
            // an adder reads wake_at after it put its job in the inbox: it wakes this thread under the lock when its
            // job is due earlier; or this thread sees the job in the inbox
            __atomic_store_n(&j.wake_at, first ? j.runs[0].due : INT64_MAX, __ATOMIC_SEQ_CST);
            if (!__atomic_load_n(&j.inbox, __ATOMIC_SEQ_CST)) {
                if (!first) pthread_cond_wait(&j.changed, &j.lock);
                else {
#ifdef _WIN32
                    SleepConditionVariableSRW(&j.changed, &j.lock, (DWORD)((j.runs[0].due - now) / 1000000 + 1), 0);
#else
                    // wait on the realtime clock of the condition, for the time that is left
                    struct timespec t;
                    clock_gettime(CLOCK_REALTIME, &t);
                    int64_t at = t.tv_sec * 1000000000LL + t.tv_nsec + (j.runs[0].due - now);
                    t.tv_sec = at / 1000000000LL; t.tv_nsec = at % 1000000000LL;
                    pthread_cond_timedwait(&j.changed, &j.lock, &t);
#endif
                }
            }
            __atomic_store_n(&j.wake_at, 0, __ATOMIC_SEQ_CST);
            continue;
        }
        // the jobs that are due run in their order, without the lock: adding and cancelling go on meanwhile
        int k = 0;
        do j.batch[k++] = j_take_first();
        while (k < J_BATCH && j_first() && j.runs[0].due <= now);
        j.nbatch = k;
        pthread_mutex_unlock(&j.lock);
        for (int i = 0; i < k; i++) j_run_job(j.batch[i]);
        pthread_mutex_lock(&j.lock);
        int64_t at = 0, again = 0;
        j_job *l = 0;
        for (int i = 0; i < k; i++) {
            j_job *x = j.batch[i];
            if (x->every > 0 && __atomic_load_n(&x->state, __ATOMIC_SEQ_CST) == J_DONE) {
                // the next time on the grid of the start; missed times are skipped
                if (!at) at = tn_monotonic();
                x->due += x->every;
                if (x->due <= at) x->due += ((at - x->due) / x->every + 1) * x->every;
                __atomic_store_n(&x->state, J_WAIT, __ATOMIC_SEQ_CST);
                x->next = l; l = x; again++;
            } else j_free(x);
        }
        if (l && !j_add_run(l, again))
            for (j_job *x = l, *nx; x; x = nx) { nx = x->next; j_free(x); }
        j.nbatch = 0;
    }
    return 0;
}
#ifdef _WIN32
static DWORD WINAPI j_loop_win(void *u) { j_loop(u); return 0; }
#endif
// Seconds in nanoseconds, at most 126 years: more, or infinity, would not fit, and the job would run at once.
static int64_t j_ns(double s) { return s > 4e9 ? 4000000000000000000 : s > 0 ? (int64_t)(s * 1e9) : 0; }
// Adds a job: first after `after` seconds, then every `every` seconds if that is above 0. Gives its number, or 0.
int64_t fdg_jobs_add(double after, double every, void *task) {
    j_job *x = calloc(1, sizeof *x);
    if (!x) { tn_fn_drop(task); return 0; }
    x->task = task;
    x->every = j_ns(every);
    if (every > 0 && x->every < 1000000) x->every = 1000000; // at most 1000 times a second
    int64_t due = x->due = tn_monotonic() + j_ns(after);
    if (!__atomic_load_n(&j.started, __ATOMIC_ACQUIRE)) {
        pthread_mutex_lock(&j.lock);
        if (!j.started) {
            tn_thread_new();
#ifdef _WIN32
            HANDLE t = CreateThread(0, (size_t)8 << 20, j_loop_win, 0, STACK_SIZE_PARAM_IS_A_RESERVATION, 0);
            if (!t) { tn_thread_lost(); pthread_mutex_unlock(&j.lock); j_free(x); return 0; }
            CloseHandle(t);
#else
            pthread_t t;
            pthread_attr_t at;
            pthread_attr_init(&at);
            pthread_attr_setstacksize(&at, (size_t)9 << 20);
            pthread_attr_setguardsize(&at, (size_t)1 << 20); // TN_GUARD in src/runtime.c
            pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
            if (pthread_create(&t, &at, j_loop, 0) != 0) { tn_thread_lost(); pthread_mutex_unlock(&j.lock); j_free(x); return 0; }
            pthread_attr_destroy(&at);
#endif
            __atomic_store_n(&j.started, 1, __ATOMIC_RELEASE);
        }
        pthread_mutex_unlock(&j.lock);
    }
    int64_t id = x->id = __atomic_fetch_add(&j.next_id, 1, __ATOMIC_RELAXED);
    x->next = __atomic_load_n(&j.inbox, __ATOMIC_RELAXED);
    while (!__atomic_compare_exchange_n(&j.inbox, &x->next, x, 1, __ATOMIC_SEQ_CST, __ATOMIC_RELAXED)) {}
    // x may be run and gone from here on
    if (due < __atomic_load_n(&j.wake_at, __ATOMIC_SEQ_CST)) {
        pthread_mutex_lock(&j.lock);
        pthread_cond_broadcast(&j.changed);
        pthread_mutex_unlock(&j.lock);
    }
    return id;
}
// Removes a job; a run that has started finishes. 1 if it was there.
_Bool fdg_jobs_cancel(int64_t id) {
    pthread_mutex_lock(&j.lock);
    j_drain();
    int found = 0;
    for (int64_t r = 0; !found && r < j.nruns; r++)
        for (int64_t i = j.runs[r].at; i < j.runs[r].n; i++) {
            j_job *x = j.runs[r].s[i].x;
            if (x->id != id) continue;
            if (__atomic_load_n(&x->state, __ATOMIC_SEQ_CST) == J_WAIT) {
                // freed when the scheduler comes to it; what the task holds goes now
                __atomic_store_n(&x->state, J_CANCEL, __ATOMIC_SEQ_CST);
                tn_fn_drop(x->task);
                x->task = 0;
                j.waiting--;
                found = 1;
            }
            break;
        }
    for (int i = 0; !found && i < j.nbatch; i++) {
        if (j.batch[i]->id != id) continue;
        // one that has not run, or an `every` one that ran and would go back to a run at the end of the batch,
        // is dropped there; one that runs stops after this run
        int s = J_WAIT, to;
        do to = s == J_WAIT || (s == J_DONE && j.batch[i]->every > 0) ? J_CANCEL : s == J_RUN ? J_STOP : -1;
        while (to >= 0 && !__atomic_compare_exchange_n(&j.batch[i]->state, &s, to, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST));
        found = to >= 0;
        break;
    }
    pthread_cond_broadcast(&j.changed);
    pthread_mutex_unlock(&j.lock);
    return found;
}
// Waits until no job is left or running.
void fdg_jobs_wait(void) {
    fflush(stdout);
    pthread_mutex_lock(&j.lock);
    j_drain();
    while (j.waiting || j.nbatch || __atomic_load_n(&j.inbox, __ATOMIC_SEQ_CST)) {
        j.waiters++;
        pthread_cond_wait(&j.changed, &j.lock);
        j.waiters--;
        j_drain();
    }
    pthread_mutex_unlock(&j.lock);
}
// jobs waiting or running
int32_t fdg_jobs_count(void) {
    pthread_mutex_lock(&j.lock);
    j_drain();
    int64_t n = j.waiting;
    for (int i = 0; i < j.nbatch; i++) {
        int s = __atomic_load_n(&j.batch[i]->state, __ATOMIC_SEQ_CST);
        n += s == J_WAIT || s == J_RUN || s == J_STOP || (s == J_DONE && j.batch[i]->every > 0);
    }
    pthread_mutex_unlock(&j.lock);
    return (int32_t)n;
}
