// The llm benchmark in C: libcurl and json-c, the Anthropic Messages API by hand.
// `client URL calls N` or `client URL stream`; prints the same sum as client.fdg.
#include <curl/curl.h>
#include <json-c/json.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *p; size_t n, cap; } buf;
static void put(buf *b, const char *s, size_t n) {
    if (b->n + n + 1 > b->cap) {
        b->cap = (b->n + n + 1) * 2;
        b->p = realloc(b->p, b->cap);
    }
    memcpy(b->p + b->n, s, n);
    b->n += n;
    b->p[b->n] = 0;
}
static size_t on_body(char *s, size_t size, size_t n, void *u) { put(u, s, size * n); return size * n; }

static const char *str_at(json_object *o, const char *k) {
    json_object *v;
    return json_object_object_get_ex(o, k, &v) ? json_object_get_string(v) : "";
}
static json_object *obj_at(json_object *o, const char *k) {
    json_object *v;
    return json_object_object_get_ex(o, k, &v) ? v : NULL;
}

typedef struct { buf line, text; long counted, out; } sse;
static json_tokener *tok;
static void on_event(sse *s, const char *d) {
    json_tokener_reset(tok);
    json_object *v = json_tokener_parse_ex(tok, d, (int)strlen(d));
    if (!v) return;
    const char *t = str_at(v, "type");
    if (!strcmp(t, "content_block_delta")) {
        json_object *delta = obj_at(v, "delta");
        if (delta && !strcmp(str_at(delta, "type"), "text_delta")) {
            const char *x = str_at(delta, "text");
            size_t n = strlen(x);
            s->counted += (long)n;
            put(&s->text, x, n);
        }
    } else if (!strcmp(t, "message_delta")) {
        json_object *u = obj_at(v, "usage");
        s->out = u ? json_object_get_int64(obj_at(u, "output_tokens")) : 0;
    } else if (!strcmp(t, "error")) {
        fprintf(stderr, "stream error\n");
        exit(1);
    }
    json_object_put(v);
}
static size_t on_stream(char *p, size_t size, size_t n, void *u) {
    sse *s = u;
    size_t len = size * n;
    char *end = p + len;
    while (p < end) {
        char *nl = memchr(p, '\n', (size_t)(end - p));
        if (!nl) { put(&s->line, p, (size_t)(end - p)); break; }
        put(&s->line, p, (size_t)(nl - p));
        if (s->line.n > 5 && !strncmp(s->line.p, "data:", 5)) on_event(s, s->line.p + 5);
        s->line.n = 0;
        p = nl + 1;
    }
    return len;
}

static void post(CURL *c, const char *url, const char *body, struct curl_slist *h, void *on, void *data) {
    curl_easy_setopt(c, CURLOPT_URL, url);
    curl_easy_setopt(c, CURLOPT_HTTPHEADER, h);
    curl_easy_setopt(c, CURLOPT_POSTFIELDS, body);
    curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, on);
    curl_easy_setopt(c, CURLOPT_WRITEDATA, data);
    CURLcode r = curl_easy_perform(c);
    long code = 0;
    curl_easy_getinfo(c, CURLINFO_RESPONSE_CODE, &code);
    if (r != CURLE_OK || code != 200) { fprintf(stderr, "failed: %d %ld\n", r, code); exit(1); }
}

static char *body(const char *prompt, int stream) {
    json_object *b = json_object_new_object(), *msgs = json_object_new_array(), *m = json_object_new_object();
    json_object_object_add(b, "model", json_object_new_string("claude-opus-5-5"));
    json_object_object_add(b, "max_tokens", json_object_new_int(16000));
    json_object_object_add(m, "role", json_object_new_string("user"));
    json_object_object_add(m, "content", json_object_new_string(prompt));
    json_object_array_add(msgs, m);
    json_object_object_add(b, "messages", msgs);
    if (stream) json_object_object_add(b, "stream", json_object_new_boolean(1));
    char *s = strdup(json_object_to_json_string_ext(b, JSON_C_TO_STRING_PLAIN));
    json_object_put(b);
    return s;
}

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    char url[512];
    snprintf(url, sizeof url, "%s/v1/messages", argv[1]);
    CURL *c = curl_easy_init();
    tok = json_tokener_new();
    struct curl_slist *h = curl_slist_append(NULL, "content-type: application/json");
    h = curl_slist_append(h, "x-api-key: bench");
    h = curl_slist_append(h, "anthropic-version: 2026-10-21");
    if (!strcmp(argv[2], "calls")) {
        long total = 0, n = atol(argv[3]);
        buf b = {0};
        for (long i = 0; i < n; i++) {
            char *req = body("Say hello.", 0);
            b.n = 0;
            post(c, url, req, h, on_body, &b);
            free(req);
            json_object *v = json_tokener_parse(b.p), *content = obj_at(v, "content");
            for (size_t k = 0; k < json_object_array_length(content); k++) {
                json_object *blk = json_object_array_get_idx(content, k);
                if (!strcmp(str_at(blk, "type"), "text")) total += (long)strlen(str_at(blk, "text"));
            }
            total += json_object_get_int64(obj_at(obj_at(v, "usage"), "output_tokens"));
            json_object_put(v);
        }
        printf("%ld\n", total);
    } else {
        sse s = {0};
        char *req = body("Write a long text.", 1);
        post(c, url, req, h, on_stream, &s);
        printf("%ld\n", s.counted + (long)s.text.n + s.out);
    }
    return 0;
}
