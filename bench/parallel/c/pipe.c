// pipe: producer -> bounded queue -> THREADS pthread workers (mix) -> bounded queue -> collector (main thread).
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define CAP 1024

typedef struct {
    uint32_t buf[CAP];
    int head, count, closed;
    pthread_mutex_t mu;
    pthread_cond_t not_empty, not_full;
} queue;

static void q_init(queue *q) {
    q->head = q->count = q->closed = 0;
    pthread_mutex_init(&q->mu, NULL);
    pthread_cond_init(&q->not_empty, NULL);
    pthread_cond_init(&q->not_full, NULL);
}

static void q_put(queue *q, uint32_t v) {
    pthread_mutex_lock(&q->mu);
    while (q->count == CAP)
        pthread_cond_wait(&q->not_full, &q->mu);
    q->buf[(q->head + q->count) % CAP] = v;
    q->count++;
    pthread_cond_signal(&q->not_empty);
    pthread_mutex_unlock(&q->mu);
}

// returns 0 when the queue is closed and empty
static int q_get(queue *q, uint32_t *v) {
    pthread_mutex_lock(&q->mu);
    while (q->count == 0 && !q->closed)
        pthread_cond_wait(&q->not_empty, &q->mu);
    if (q->count == 0) {
        pthread_mutex_unlock(&q->mu);
        return 0;
    }
    *v = q->buf[q->head];
    q->head = (q->head + 1) % CAP;
    q->count--;
    pthread_cond_signal(&q->not_full);
    pthread_mutex_unlock(&q->mu);
    return 1;
}

static void q_close(queue *q) {
    pthread_mutex_lock(&q->mu);
    q->closed = 1;
    pthread_cond_broadcast(&q->not_empty);
    pthread_mutex_unlock(&q->mu);
}

static queue in, out;
static int64_t n;

static uint32_t mix(uint32_t h) {
    for (int i = 0; i < 100; i++)
        h = h * 1664525u + 1013904223u;
    return h;
}

static void *producer(void *arg) {
    (void)arg;
    for (int64_t i = 0; i < n; i++)
        q_put(&in, (uint32_t)i);
    q_close(&in);
    return NULL;
}

static void *worker(void *arg) {
    (void)arg;
    uint32_t v;
    while (q_get(&in, &v))
        q_put(&out, mix(v));
    return NULL;
}

int main(int argc, char **argv) {
    n = argc > 1 ? atoll(argv[1]) : 2000000;
    const char *t = getenv("THREADS");
    int threads = t ? atoi(t) : 28;
    q_init(&in);
    q_init(&out);
    pthread_t prod, *workers = malloc(threads * sizeof *workers);
    pthread_create(&prod, NULL, producer, NULL);
    for (int i = 0; i < threads; i++)
        pthread_create(&workers[i], NULL, worker, NULL);
    int64_t total = 0;
    uint32_t v;
    for (int64_t i = 0; i < n; i++) {
        q_get(&out, &v);
        total += v;
    }
    pthread_join(prod, NULL);
    for (int i = 0; i < threads; i++)
        pthread_join(workers[i], NULL);
    printf("%lld\n", (long long)total);
    free(workers);
    return 0;
}
