// The bounded pthread queue of pipe.c, with a capacity for each probe.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <inttypes.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

typedef struct {
    int32_t *buf;
    int capacity, head, count, closed;
    pthread_mutex_t mu;
    pthread_cond_t not_empty, not_full;
} queue;

static void q_init(queue *q, int capacity) {
    q->buf = malloc(capacity * sizeof *q->buf);
    if (!q->buf || pthread_mutex_init(&q->mu, NULL) ||
        pthread_cond_init(&q->not_empty, NULL) || pthread_cond_init(&q->not_full, NULL)) abort();
    q->capacity = capacity;
    q->head = q->count = q->closed = 0;
}

static void q_put(queue *q, int32_t value) {
    pthread_mutex_lock(&q->mu);
    while (q->count == q->capacity)
        pthread_cond_wait(&q->not_full, &q->mu);
    q->buf[(q->head + q->count) % q->capacity] = value;
    q->count++;
    pthread_cond_signal(&q->not_empty);
    pthread_mutex_unlock(&q->mu);
}

static int q_get(queue *q, int32_t *value) {
    pthread_mutex_lock(&q->mu);
    while (q->count == 0 && !q->closed)
        pthread_cond_wait(&q->not_empty, &q->mu);
    if (q->count == 0) {
        pthread_mutex_unlock(&q->mu);
        return 0;
    }
    *value = q->buf[q->head];
    q->head = (q->head + 1) % q->capacity;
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

static void q_destroy(queue *q) {
    pthread_mutex_destroy(&q->mu);
    pthread_cond_destroy(&q->not_empty);
    pthread_cond_destroy(&q->not_full);
    free(q->buf);
}

typedef struct {
    queue input, reply;
    int32_t size;
} exchange;

static void *answer(void *arg) {
    exchange *x = arg;
    int32_t i = 0, v;
    while (q_get(&x->input, &v)) {
        if (v != i) abort();
        i++;
        if (i % x->size == 0) q_put(&x->reply, i);
    }
    return NULL;
}

static int64_t now_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) abort();
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static int compare(const void *a, const void *b) {
    int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
    return (x > y) - (x < y);
}

static void probe(int capacity, int size, int gap, int n) {
    exchange x;
    q_init(&x.input, capacity);
    q_init(&x.reply, capacity);
    x.size = size;
    pthread_t worker;
    if (pthread_create(&worker, NULL, answer, &x)) abort();
    int64_t *samples = malloc(n * sizeof *samples);
    if (!samples) abort();
    for (int i = 0; i <= n; i++) {
        if (gap > 0) {
            struct timespec pause = {gap / 1000, (gap % 1000) * 1000000L};
            while (nanosleep(&pause, &pause)) if (errno != EINTR) abort();
        }
        int64_t start = now_ns();
        for (int j = 0; j < size; j++) q_put(&x.input, i * size + j);
        int32_t got;
        if (!q_get(&x.reply, &got)) abort();
        int64_t elapsed = now_ns() - start;
        if (got != (i + 1) * size) abort();
        if (i > 0) samples[i - 1] = elapsed;
    }
    q_close(&x.input);
    if (pthread_join(worker, NULL)) abort();
    q_close(&x.reply);
    q_destroy(&x.input);
    q_destroy(&x.reply);
    qsort(samples, n, sizeof *samples, compare);
    printf("%d %d %d %d %" PRId64 " %" PRId64 " %" PRId64 "\n", capacity, size, gap, n,
           samples[(50*n-1)/100], samples[(95*n-1)/100], samples[(99*n-1)/100]);
    free(samples);
}

int main(void) {
    puts("capacity messages gap_ms samples p50_ns p95_ns p99_ns");
    probe(1, 1, 0, 5000);
    probe(64, 1, 0, 5000);
    probe(1024, 1, 0, 5000);
    probe(1024, 1, 2, 100);
    probe(64, 32, 0, 500);
    probe(64, 128, 0, 500);
    probe(1024, 32, 0, 500);
    probe(1024, 128, 0, 500);
    return 0;
}
