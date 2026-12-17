// Sends N messages to the SMTP server at URL with libcurl, reusing one handle (and so its connection). Usage: send URL N
#include <curl/curl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char *p; size_t n; } src;
static size_t feed(char *to, size_t size, size_t k, void *u) {
    src *s = u;
    size_t n = size * k < s->n ? size * k : s->n;
    memcpy(to, s->p, n);
    s->p += n; s->n -= n;
    return n;
}

int main(int argc, char **argv) {
    int n = atoi(argv[2]);
    curl_global_init(CURL_GLOBAL_DEFAULT);
    CURL *e = curl_easy_init();
    for (int i = 0; i < n; i++) {
        char msg[512];
        int len = snprintf(msg, sizeof msg, "From: me@example.com\r\nTo: you@example.com\r\nSubject: Report %d\r\n\r\nHello,\r\nthe numbers are in.\r\n", i);
        src s = { msg, (size_t)len };
        struct curl_slist *to = curl_slist_append(0, "<you@example.com>");
        curl_easy_setopt(e, CURLOPT_URL, argv[1]);
        curl_easy_setopt(e, CURLOPT_MAIL_FROM, "<me@example.com>");
        curl_easy_setopt(e, CURLOPT_MAIL_RCPT, to);
        curl_easy_setopt(e, CURLOPT_READFUNCTION, feed);
        curl_easy_setopt(e, CURLOPT_READDATA, &s);
        curl_easy_setopt(e, CURLOPT_UPLOAD, 1L);
        CURLcode r = curl_easy_perform(e);
        curl_slist_free_all(to);
        if (r) { fprintf(stderr, "%s\n", curl_easy_strerror(r)); return 1; }
    }
    printf("%d\n", n);
}
