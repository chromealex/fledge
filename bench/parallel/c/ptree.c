// ptree: 10 times build a binary tree of depth n and count its nodes, both with OpenMP tasks (fork-join).
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define CUT 10 // subtrees of at most this depth are handled without new tasks

typedef struct node {
    struct node *left, *right;
} node;

static node *build(int d) {
    node *t = malloc(sizeof *t);
    t->left = t->right = NULL;
    if (d > 0) {
        if (d > CUT) {
#pragma omp task shared(t)
            t->left = build(d - 1);
            t->right = build(d - 1);
#pragma omp taskwait
        } else {
            t->left = build(d - 1);
            t->right = build(d - 1);
        }
    }
    return t;
}

static int64_t count(node *t, int d) {
    if (!t->left)
        return 1;
    int64_t l, r;
    if (d > CUT) {
#pragma omp task shared(l)
        l = count(t->left, d - 1);
        r = count(t->right, d - 1);
#pragma omp taskwait
    } else {
        l = count(t->left, d - 1);
        r = count(t->right, d - 1);
    }
    return 1 + l + r;
}

static void release(node *t) {
    if (t->left) {
        release(t->left);
        release(t->right);
    }
    free(t);
}

int main(int argc, char **argv) {
    int d = argc > 1 ? atoi(argv[1]) : 20;
    int64_t total = 0;
#pragma omp parallel
#pragma omp single
    for (int k = 0; k < 10; k++) {
        node *t = build(d);
        total += count(t, d);
        release(t);
    }
    printf("%lld\n", (long long)total);
    return 0;
}
