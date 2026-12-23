// see churn.fdg
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { int id; char *name; int *next; int n; } Node;
static long sums[1024];

static Node *node(int id, const char *name, int n, int i, int t) {
    Node *x = malloc(sizeof *x);
    x->id = id; x->name = strdup(name); x->n = n; x->next = NULL;
    if (n) { x->next = malloc(4 * sizeof(int)); x->next[0] = i; x->next[1] = t; x->next[2] = 3; x->next[3] = 4; }
    return x;
}
static void drop(Node *x) { free(x->name); free(x->next); free(x); }

static void *work(void *arg) {
    int t = (int)(long)arg; long total = 0; char text[32];
    Node *live[1000];
    for (int i = 0; i < 1000; i++) live[i] = node(i, "", 0, 0, 0);
    for (int i = 0; i < 20000000; i++) {
        int at = (int)((unsigned)i * 7u % 1000u);
        Node *x = live[at];
        total += x->id + (long)strlen(x->name) + x->n;
        drop(x);
        snprintf(text, sizeof text, "node %d", i % 1000);
        live[at] = node(i % 1000 + t, text, 4, i, t);
    }
    for (int i = 0; i < 1000; i++) drop(live[i]);
    sums[t] = total;
    return NULL;
}

int main(int argc, char **argv) {
    int threads = atoi(argv[argc - 1]); pthread_t p[1024]; long all = 0;
    for (int t = 0; t < threads; t++) pthread_create(&p[t], NULL, work, (void *)(long)t);
    for (int t = 0; t < threads; t++) { pthread_join(p[t], NULL); all += sums[t]; }
    printf("%ld\n", all);
}
