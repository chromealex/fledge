#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct Tree { struct Tree *left, *right; } Tree;

static Tree *build(int64_t depth) {
    Tree *t = malloc(sizeof *t);
    t->left = depth > 0 ? build(depth - 1) : NULL;
    t->right = depth > 0 ? build(depth - 1) : NULL;
    return t;
}
static int64_t size(const Tree *t) { return t->left ? 1 + size(t->left) + size(t->right) : 1; }
static void drop(Tree *t) {
    if (t->left) { drop(t->left); drop(t->right); }
    free(t);
}

int main(void) {
    volatile int64_t vtop = 16;
    int64_t top = vtop;
    Tree *longest = build(top);
    for (int64_t depth = 4; depth <= top; depth += 4) {
        int64_t rounds = (int64_t)1 << (top - depth + 4), total = 0;
        for (int64_t i = 0; i < rounds; i++) {
            Tree *t = build(depth);
            total += size(t);
            drop(t);
        }
        printf("%lld trees of depth %lld: %lld\n", (long long)rounds, (long long)depth, (long long)total);
    }
    printf("%lld\n", (long long)size(longest));
    drop(longest);
}
