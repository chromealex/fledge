#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int32_t id, score; char name[16]; } Person;

// qsort is not stable, so ties are decided by the earlier order
static int by_score(const void *x, const void *y) {
    const Person *a = x, *b = y;
    if (a->score != b->score) return a->score < b->score ? 1 : -1;
    return (a->id > b->id) - (a->id < b->id);
}
static int by_name(const void *x, const void *y) {
    const Person *a = x, *b = y;
    int c = strcmp(a->name, b->name);
    return c ? c : by_score(x, y);
}
static int64_t check(const Person *p, size_t n) {
    int64_t h = 0;
    for (size_t i = 0; i < n; i++) h = (h * 31 + p[i].id) % 1000000007;
    return h;
}

int main(void) {
    size_t n = 1000000;
    Person *people = malloc(n * sizeof *people);
    int64_t x = 42;
    for (size_t i = 0; i < n; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        people[i].id = (int32_t)i;
        people[i].score = (int32_t)(x / 1024 % 100000);
        snprintf(people[i].name, sizeof people[i].name, "user%lld", (long long)(x % 900000));
    }
    qsort(people, n, sizeof *people, by_score);
    printf("%lld\n", (long long)check(people, n));
    qsort(people, n, sizeof *people, by_name);
    printf("%lld\n", (long long)check(people, n));
    free(people);
}
