// C side of the standard module `jobs` (std/jobs.fdg): one scheduler thread runs `fn task()` later or regularly.
// Each run has its own memory and its own guard against runtime errors; see spec/concurrency.md.
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

char *tn_mark(void);
void tn_release(char *m);
void tn_thread_init(void);
const char *tn_guarded(void (*f)(void *), void *arg);

typedef struct j_job { int64_t id, due, every; void (*task)(void); struct j_job *next; } j_job;
static struct {
    pthread_mutex_t lock;
    pthread_cond_t changed;
    j_job *jobs;      // ordered by due time
    int64_t next_id, running; // running: the job that runs now, or 0
    int stop_running;          // it was cancelled while it ran
    int started;
} j = { .lock = PTHREAD_MUTEX_INITIALIZER, .changed = PTHREAD_COND_INITIALIZER, .next_id = 1 };

static int64_t j_now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000000LL + t.tv_nsec; }
static void j_insert(j_job *x) {
    j_job **p = &j.jobs;
    while (*p && (*p)->due <= x->due) p = &(*p)->next;
    x->next = *p;
    *p = x;
}
static void j_call(void *u) { ((void (*)(void))u)(); }
static void *j_loop(void *u) {
    (void)u;
    tn_thread_init();
    sigset_t all;
    sigfillset(&all);
    sigdelset(&all, SIGSEGV); sigdelset(&all, SIGBUS); sigdelset(&all, SIGILL); sigdelset(&all, SIGFPE);
    pthread_sigmask(SIG_BLOCK, &all, 0);
    pthread_mutex_lock(&j.lock);
    for (;;) {
        if (!j.jobs) { pthread_cond_wait(&j.changed, &j.lock); continue; }
        int64_t now = j_now();
        j_job *x = j.jobs;
        if (x->due > now) {
            // wait on the realtime clock of the condition, for the time that is left
            struct timespec t;
            clock_gettime(CLOCK_REALTIME, &t);
            int64_t at = t.tv_sec * 1000000000LL + t.tv_nsec + (x->due - now);
            t.tv_sec = at / 1000000000LL; t.tv_nsec = at % 1000000000LL;
            pthread_cond_timedwait(&j.changed, &j.lock, &t);
            continue;
        }
        j.jobs = x->next;
        j.running = x->id;
        j.stop_running = 0;
        pthread_mutex_unlock(&j.lock);
        char *m = tn_mark();
        const char *err = tn_guarded(j_call, (void *)x->task);
        if (err) fprintf(stderr, "{\"ok\":false,\"runtime_error\":%s,\"job\":%lld}\n", err, (long long)x->id);
        tn_release(m);
        pthread_mutex_lock(&j.lock);
        j.running = 0;
        if (x->every > 0 && !j.stop_running) {
            // the next time on the grid of the start; missed times are skipped
            int64_t n = j_now();
            x->due += x->every;
            if (x->due <= n) x->due += ((n - x->due) / x->every + 1) * x->every;
            j_insert(x);
        } else free(x);
        pthread_cond_broadcast(&j.changed);
    }
    return 0;
}
// Adds a job: first after `after` seconds, then every `every` seconds if that is above 0. Gives its number, or 0.
int64_t fdg_jobs_add(double after, double every, void (*task)(void)) {
    j_job *x = calloc(1, sizeof *x);
    if (!x) return 0;
    x->task = task;
    x->every = every > 0 ? (int64_t)(every * 1e9) : 0;
    if (every > 0 && x->every < 1000000) x->every = 1000000; // at most 1000 times a second
    x->due = j_now() + (after > 0 ? (int64_t)(after * 1e9) : 0);
    pthread_mutex_lock(&j.lock);
    if (!j.started) {
        pthread_t t;
        pthread_attr_t at;
        pthread_attr_init(&at);
        pthread_attr_setstacksize(&at, (size_t)8 << 20);
        pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
        if (pthread_create(&t, &at, j_loop, 0) != 0) { pthread_mutex_unlock(&j.lock); free(x); return 0; }
        pthread_attr_destroy(&at);
        j.started = 1;
    }
    x->id = j.next_id++;
    j_insert(x);
    pthread_cond_broadcast(&j.changed);
    pthread_mutex_unlock(&j.lock);
    return x->id;
}
// Removes a job; a run that has started finishes. 1 if it was there.
_Bool fdg_jobs_cancel(int64_t id) {
    pthread_mutex_lock(&j.lock);
    int found = 0;
    for (j_job **p = &j.jobs; *p; p = &(*p)->next)
        if ((*p)->id == id) { j_job *x = *p; *p = x->next; free(x); found = 1; break; }
    if (!found && id && j.running == id && !j.stop_running) j.stop_running = found = 1;
    pthread_cond_broadcast(&j.changed);
    pthread_mutex_unlock(&j.lock);
    return found;
}
// Waits until no job is left or running.
void fdg_jobs_wait(void) {
    fflush(stdout);
    pthread_mutex_lock(&j.lock);
    while (j.jobs || j.running) pthread_cond_wait(&j.changed, &j.lock);
    pthread_mutex_unlock(&j.lock);
}
// jobs waiting or running
int32_t fdg_jobs_count(void) {
    pthread_mutex_lock(&j.lock);
    int32_t n = j.running ? 1 : 0;
    for (j_job *x = j.jobs; x; x = x->next) n++;
    pthread_mutex_unlock(&j.lock);
    return n;
}
