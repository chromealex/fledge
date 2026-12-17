#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *p; size_t len, cap; } Buf;

static void need(Buf *b, size_t n) {
    if (b->cap - b->len >= n) return;
    while (b->cap - b->len < n) b->cap = b->cap ? b->cap * 2 : 1024;
    b->p = realloc(b->p, b->cap);
}

int main(void) {
    Buf csv = {0}, out = {0};
    int64_t x = 42;
    for (int i = 0; i < 1000000; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        need(&csv, 64);
        csv.len += (size_t)snprintf(csv.p + csv.len, 64, "%d,item%lld,%lld\n", i, (long long)(x % 5000), (long long)(x / 5000 % 1000));
    }
    printf("%zu\n", csv.len);

    int64_t total = 0;
    for (char *line = csv.p, *end = csv.p + csv.len; line < end;) {
        char *stop = memchr(line, '\n', (size_t)(end - line));
        char *name = (char *)memchr(line, ',', (size_t)(stop - line)) + 1;
        char *num = (char *)memchr(name, ',', (size_t)(stop - name)) + 1;
        int64_t price = strtoll(num, NULL, 10);
        if (price >= 100) {
            total += price;
            need(&out, (size_t)(stop - name) + 2);
            if (out.len) out.p[out.len++] = ';';
            for (char *c = name; c < num - 1; c++) out.p[out.len++] = (char)toupper((unsigned char)*c);
            out.p[out.len++] = '=';
            memcpy(out.p + out.len, num, (size_t)(stop - num));
            out.len += (size_t)(stop - num);
        }
        line = stop + 1;
    }
    printf("%lld\n%zu\n%.60s\n", (long long)total, out.len, out.p);
    free(csv.p);
    free(out.p);
}
