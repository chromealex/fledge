// C side of the standard module `llm` (std/llm.fdg): small JSON helpers for requests, answers and server-sent
// events. Only the C library. Values come back as zero-terminated text, copied by the runtime, so each result
// lives in a buffer of the calling thread until its next call.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// capabilities (spec/permissions.md): marks the next http request of this thread as the llm module's own
void tn_cap_llm(void);
void fdg_llm_net(void) { tn_cap_llm(); }

typedef struct { char *p; size_t n, cap; } l_buf;
static __thread l_buf l_out;

static int l_put(l_buf *b, const char *s, size_t n) {
    if (b->n + n + 1 > b->cap) {
        size_t c = b->cap ? b->cap : 256;
        while (c < b->n + n + 1) c *= 2;
        char *q = realloc(b->p, c);
        if (!q) return 0;
        b->p = q; b->cap = c;
    }
    memcpy(b->p + b->n, s, n);
    b->n += n;
    b->p[b->n] = 0;
    return 1;
}
static const char *l_result(const char *s, size_t n) {
    l_out.n = 0;
    if (!l_put(&l_out, s, n)) return "";
    return l_out.p;
}

// Growing texts for the pieces of a stream: one buffer instead of an array of small texts.
void *fdg_llm_buf(void) { return calloc(1, sizeof(l_buf)); }
void fdg_llm_add(void *b, const char *s) { if (b) l_put(b, s, strlen(s)); }
const char *fdg_llm_whole(void *b) { return b && ((l_buf *)b)->p ? ((l_buf *)b)->p : ""; }
void fdg_llm_drop(void *b) { if (b) free(((l_buf *)b)->p); free(b); }
int64_t fdg_llm_size(void *b) { return b ? (int64_t)((l_buf *)b)->n : 0; }
// bytes from..to of buffer src added to b: a text block that has to keep its own text
void fdg_llm_add_range(void *b, void *src, int64_t from, int64_t to) {
    l_buf *s = src;
    if (b && s && s->p && 0 <= from && from <= to && (size_t)to <= s->n) l_put(b, s->p + from, (size_t)(to - from));
}
static void l_quote_into(l_buf *b, const char *p, const char *end);
// bytes from..to of buffer src (or all of text s when src is null) added to b as a JSON string
void fdg_llm_add_quoted(void *b, void *src, int64_t from, int64_t to, const char *s) {
    if (!b) return;
    l_buf *t = src;
    if (!t) l_quote_into(b, s, s + strlen(s));
    else if (t->p && 0 <= from && from <= to && (size_t)to <= t->n) l_quote_into(b, t->p + from, t->p + to);
    else l_quote_into(b, "", "");
}

static const char *l_ws(const char *p) {
    while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r') p++;
    return p;
}
// end of the JSON value at p, or NULL when it is not one
static const char *l_skip(const char *p, int depth) {
    p = l_ws(p);
    if (depth > 200) return 0;
    switch (*p) {
    case '"':
        for (p++; *p && *p != '"'; p++) {
            if (*p == '\\') { if (!*++p) return 0; }
        }
        return *p ? p + 1 : 0;
    case '{': case '[': {
        char close = *p == '{' ? '}' : ']';
        p = l_ws(p + 1);
        if (*p == close) return p + 1;
        for (;;) {
            if (close == '}') {
                if (*p != '"') return 0;
                if (!(p = l_skip(p, depth + 1))) return 0;
                p = l_ws(p);
                if (*p++ != ':') return 0;
            }
            if (!(p = l_skip(p, depth + 1))) return 0;
            p = l_ws(p);
            if (*p == ',') { p = l_ws(p + 1); continue; }
            if (*p == close) return p + 1;
            return 0;
        }
    }
    case 't': return strncmp(p, "true", 4) ? 0 : p + 4;
    case 'f': return strncmp(p, "false", 5) ? 0 : p + 5;
    case 'n': return strncmp(p, "null", 4) ? 0 : p + 4;
    default: {
        const char *s = p;
        if (*p == '-') p++;
        while ((*p >= '0' && *p <= '9') || *p == '.' || *p == 'e' || *p == 'E' || *p == '+' || *p == '-') p++;
        return p > s && (p[-1] >= '0' && p[-1] <= '9') ? p : 0;
    }
    }
}

// the value at one step of a path: a key of an object, or an index of an array
static const char *l_step(const char *p, const char *key, size_t kn) {
    p = l_ws(p);
    if (*p == '{') {
        p = l_ws(p + 1);
        if (*p == '}') return 0;
        for (;;) {
            if (*p != '"') return 0;
            const char *ks = p + 1, *ke = l_skip(p, 0);
            if (!ke) return 0;
            int same = (size_t)(ke - 1 - ks) == kn && !memcmp(ks, key, kn);
            p = l_ws(ke);
            if (*p++ != ':') return 0;
            p = l_ws(p);
            if (same) return p;
            if (!(p = l_skip(p, 0))) return 0;
            p = l_ws(p);
            if (*p != ',') return 0;
            p = l_ws(p + 1);
        }
    }
    if (*p == '[') {
        long want = 0;
        for (size_t i = 0; i < kn; i++) {
            if (key[i] < '0' || key[i] > '9') return 0;
            want = want * 10 + (key[i] - '0');
        }
        p = l_ws(p + 1);
        if (*p == ']') return 0;
        for (long i = 0;; i++) {
            if (i == want) return p;
            if (!(p = l_skip(p, 0))) return 0;
            p = l_ws(p);
            if (*p != ',') return 0;
            p = l_ws(p + 1);
        }
    }
    return 0;
}
static const char *l_find(const char *json, const char *path) {
    const char *p = json;
    while (*path) {
        const char *dot = strchr(path, '.');
        size_t kn = dot ? (size_t)(dot - path) : strlen(path);
        if (!(p = l_step(p, path, kn))) return 0;
        path += kn + (dot ? 1 : 0);
    }
    return l_ws(p);
}

// the JSON text of the value at path ("content.0.text"), or "" when it is missing
const char *fdg_llm_get(const char *json, const char *path) {
    const char *v = l_find(json, path);
    const char *e = v ? l_skip(v, 0) : 0;
    return e ? l_result(v, (size_t)(e - v)) : "";
}

static int l_hex4(const char *p, unsigned *u) {
    *u = 0;
    for (int i = 0; i < 4; i++) {
        char c = p[i];
        *u <<= 4;
        if (c >= '0' && c <= '9') *u |= (unsigned)(c - '0');
        else if (c >= 'a' && c <= 'f') *u |= (unsigned)(c - 'a' + 10);
        else if (c >= 'A' && c <= 'F') *u |= (unsigned)(c - 'A' + 10);
        else return 0;
    }
    return 1;
}
static void l_utf8(l_buf *b, unsigned u) {
    char t[4];
    size_t n;
    if (u < 0x80) { t[0] = (char)u; n = 1; }
    else if (u < 0x800) { t[0] = (char)(0xC0 | u >> 6); t[1] = (char)(0x80 | (u & 63)); n = 2; }
    else if (u < 0x10000) { t[0] = (char)(0xE0 | u >> 12); t[1] = (char)(0x80 | (u >> 6 & 63)); t[2] = (char)(0x80 | (u & 63)); n = 3; }
    else { t[0] = (char)(0xF0 | u >> 18); t[1] = (char)(0x80 | (u >> 12 & 63)); t[2] = (char)(0x80 | (u >> 6 & 63)); t[3] = (char)(0x80 | (u & 63)); n = 4; }
    l_put(b, t, n);
}
// a JSON string decoded (\u0000 is left out); null is ""; other values as they are
static const char *l_decode(const char *v, const char *end) {
    if (!v || !end) return "";
    if (*v == 'n') return "";
    if (*v != '"') return l_result(v, (size_t)(end - v));
    l_out.n = 0;
    l_put(&l_out, "", 0);
    const char *p = v + 1, *stop = end - 1;
    while (p < stop) {
        const char *s = p;
        while (p < stop && *p != '\\') p++;
        if (p > s) l_put(&l_out, s, (size_t)(p - s));
        if (p >= stop) break;
        char c = p[1], o = 0;
        p += 2;
        switch (c) {
        case 'n': o = '\n'; break;
        case 't': o = '\t'; break;
        case 'r': o = '\r'; break;
        case 'b': o = '\b'; break;
        case 'f': o = '\f'; break;
        case 'u': {
            unsigned u, w;
            if (p + 4 > stop || !l_hex4(p, &u)) break;
            p += 4;
            if (u >= 0xD800 && u < 0xDC00 && p + 6 <= stop && p[0] == '\\' && p[1] == 'u' && l_hex4(p + 2, &w) && w >= 0xDC00 && w < 0xE000) {
                u = 0x10000 + ((u - 0xD800) << 10) + (w - 0xDC00);
                p += 6;
            }
            if (u) l_utf8(&l_out, u);
            continue;
        }
        default: o = c;
        }
        if (o) l_put(&l_out, &o, 1);
    }
    return l_out.p ? l_out.p : "";
}

// the value at path as text: a string decoded, null or missing "", a number or object as JSON
const char *fdg_llm_text(const char *json, const char *path) {
    const char *v = l_find(json, path);
    return v ? l_decode(v, l_skip(v, 0)) : "";
}

// items of the array at path; -1 when there is none
int64_t fdg_llm_count(const char *json, const char *path) {
    const char *p = l_find(json, path);
    if (!p || *p != '[') return -1;
    p = l_ws(p + 1);
    if (*p == ']') return 0;
    for (int64_t n = 1;; n++) {
        if (!(p = l_skip(p, 0))) return -1;
        p = l_ws(p);
        if (*p != ',') return n;
        p = l_ws(p + 1);
    }
}

// whether the text is one JSON value
int64_t fdg_llm_valid(const char *json) {
    const char *e = l_skip(json, 0);
    return e && *l_ws(e) == 0;
}

// the text as a JSON string with quotes
const char *fdg_llm_quote(const char *s) {
    l_out.n = 0;
    l_quote_into(&l_out, s, s + strlen(s));
    return l_out.p ? l_out.p : "";
}
static void l_quote_into(l_buf *b, const char *p, const char *end) {
    static const char hex[] = "0123456789abcdef";
    l_put(b, "\"", 1);
    for (;;) {
        const char *r = p;
        while (p < end && *p != '"' && *p != '\\' && (unsigned char)*p >= 0x20) p++;
        if (p > r) l_put(b, r, (size_t)(p - r));
        if (p >= end) break;
        char e[6] = { '\\', 0 };
        switch (*p) {
        case '"': e[1] = '"'; l_put(b, e, 2); break;
        case '\\': e[1] = '\\'; l_put(b, e, 2); break;
        case '\n': e[1] = 'n'; l_put(b, e, 2); break;
        case '\r': e[1] = 'r'; l_put(b, e, 2); break;
        case '\t': e[1] = 't'; l_put(b, e, 2); break;
        default:
            e[1] = 'u'; e[2] = '0'; e[3] = '0'; e[4] = hex[(unsigned char)*p >> 4]; e[5] = hex[*p & 15];
            l_put(b, e, 6);
        }
        p++;
    }
    l_put(b, "\"", 1);
}

// The common event of a stream, a piece of text, in one call: for a line "data: {...}" that holds only a text
// delta (Anthropic content_block_delta with text_delta to block, the open one; OpenAI, block -1:
// choices.0.delta.content without tool calls, end or usage) its text; "\x01" for any other line, which
// std/llm.fdg then reads field by field.
const char *fdg_llm_piece(const char *line, int64_t block) {
    static const char other[] = "\x01";
    if (strncmp(line, "data:", 5)) return other;
    const char *json = line + 5, *v, *e;
    if (block >= 0) {
        v = l_find(json, "type");
        if (!v || strncmp(v, "\"content_block_delta\"", 21)) return other;
        v = l_find(json, "index");
        if (!v || *v < '0' || *v > '9') return other;
        char *end;
        long long i = strtoll(v, &end, 10);
        if (i != block || (*end != ',' && *end != '}' && *end != ' ')) return other;
        v = l_find(json, "delta.type");
        if (!v || strncmp(v, "\"text_delta\"", 12)) return other;
        v = l_find(json, "delta.text");
    } else {
        v = l_find(json, "choices.0.finish_reason");
        if (v && *v != 'n') return other;
        v = l_find(json, "usage");
        if (v && *v != 'n') return other;
        v = l_find(json, "choices.0.delta.tool_calls");
        if (v && *v != 'n') return other;
        v = l_find(json, "choices.0.delta.content");
    }
    if (!v || *v != '"' || !(e = l_skip(v, 0))) return other;
    return l_decode(v, e);
}
