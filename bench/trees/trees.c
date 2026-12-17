#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct Tree { struct Tree *left, *right; } Tree;

static Tree *build(int32_t depth) {
    Tree *t = malloc(sizeof *t);
    t->left = depth > 0 ? build(depth - 1) : NULL;
    t->right = depth > 0 ? build(depth - 1) : NULL;
    return t;
}
static int32_t size(const Tree *t) { return t->left ? 1 + size(t->left) + size(t->right) : 1; }
static void drop(Tree *t) {
    if (t->left) { drop(t->left); drop(t->right); }
    free(t);
}

int main(void) {
    volatile int32_t vtop = 16;
    int32_t top = vtop;
    Tree *longest = build(top);
    for (int32_t depth = 4; depth <= top; depth += 4) {
        int32_t rounds = (int32_t)1 << (top - depth + 4), total = 0;
        for (int32_t i = 0; i < rounds; i++) {
            Tree *t = build(depth);
            total += size(t);
            drop(t);
        }
        printf("%d trees of depth %d: %d\n", rounds, depth, total);
    }
    printf("%d\n", size(longest));
    drop(longest);
}
