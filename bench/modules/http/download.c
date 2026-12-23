// Downloads URL N times with libcurl, keeping each body in memory as the other programs do, and prints the bytes.
// Usage: download URL N
#include <curl/curl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *p; size_t n, cap; } buf;

static size_t keep(char *d, size_t size, size_t k, void *u) {
    buf *b = u;
    size_t n = size * k;
    if (b->n + n > b->cap) {
        size_t cap = b->cap ? b->cap : 65536;
        while (cap < b->n + n) cap *= 2;
        char *p = realloc(b->p, cap);
        if (!p) return 0;
        b->p = p;
        b->cap = cap;
    }
    memcpy(b->p + b->n, d, n);
    b->n += n;
    return n;
}

int main(int argc, char **argv) {
    (void)argc;
    int n = atoi(argv[2]);
    long long total = 0;
    CURL *c = curl_easy_init();
    for (int i = 0; i < n; i++) {
        buf b = {0};
        curl_easy_setopt(c, CURLOPT_URL, argv[1]);
        curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, keep);
        curl_easy_setopt(c, CURLOPT_WRITEDATA, &b);
        if (curl_easy_perform(c) != CURLE_OK) return 1;
        total += (long long)b.n;
        free(b.p);
    }
    curl_easy_cleanup(c);
    printf("%lld\n", total);
    return 0;
}
