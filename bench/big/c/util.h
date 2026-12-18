/* What C lacks for minidb: growable arrays, string helpers, hash maps that keep insertion order,
 * a stable merge sort. */
#ifndef MINIDB_UTIL_H
#define MINIDB_UTIL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

/* ---- memory ---- */
void *xmalloc(size_t n);
void *xcalloc(size_t count, size_t size);
void *xrealloc(void *p, size_t n);

/* ---- growable arrays: any struct { T *data; int len; int cap; } ---- */
#define DEFINE_VEC(Name, T) \
    typedef struct {        \
        T *data;            \
        int len;            \
        int cap;            \
    } Name;

/* new storage for one more item; returns the (moved) data */
void *vec_grow(void *data, int *cap, size_t elem);

#define VEC_PUSH(v, ...)                                                      \
    do {                                                                      \
        if ((v)->len == (v)->cap)                                             \
            (v)->data = vec_grow((v)->data, &(v)->cap, sizeof *(v)->data);    \
        (v)->data[(v)->len++] = (__VA_ARGS__);                                \
    } while (0)

#define VEC_FREE(v)          \
    do {                     \
        free((v)->data);     \
        (v)->data = NULL;    \
        (v)->len = 0;        \
        (v)->cap = 0;        \
    } while (0)

DEFINE_VEC(IntVec, int)
DEFINE_VEC(LongVec, int64_t)
DEFINE_VEC(BoolVec, bool)
DEFINE_VEC(StrVec, char *)

IntVec intvec_copy(const IntVec *v);
IntVec intvec_range(int a, int b); /* a .. b-1 */

/* ---- strings: NUL-terminated byte strings, treated as immutable once built ---- */
char *str_dup(const char *s);
char *str_slice(const char *s, int a, int b); /* bytes a .. b-1, new string */
char *str_upper(const char *s);
char *str_lower(const char *s);
char *str_fmt(const char *fmt, ...)
#if defined(__GNUC__)
    __attribute__((format(printf, 1, 2)))
#endif
    ;
bool str_eq(const char *a, const char *b);
bool str_starts(const char *s, const char *prefix);
bool str_contains(const char *s, const char *part);
/* the parts of s between the separators, each a new string ("" gives [""]) */
StrVec str_split(const char *s, const char *sep);
/* the same for a one-byte separator, done in place: separators become NULs, the parts point into s */
void str_split_inplace(char *s, char sep, StrVec *out);

/* a string being built; data is always NUL-terminated */
typedef struct {
    char *data;
    int len;
    int cap;
} StrBuf;

void sb_init(StrBuf *b);
void sb_clear(StrBuf *b);
void sb_addn(StrBuf *b, const char *s, int n);
void sb_add(StrBuf *b, const char *s);
void sb_addc(StrBuf *b, char c);
void sb_add_long(StrBuf *b, int64_t v);
void sb_fill(StrBuf *b, char c, int n); /* n copies of c (nothing when n <= 0) */
char *sb_take(StrBuf *b);               /* the built string; the buffer becomes empty */

/* ---- hash maps keeping insertion order ---- */
typedef union {
    int64_t i;
    void *p;
} MapVal;

typedef struct {
    int64_t key;
    MapVal val;
    bool live;
} IntMapEntry;

typedef struct {
    IntMapEntry *entries; /* in insertion order; removed ones are not live */
    int len;              /* entries used, live or not */
    int cap;
    int count;            /* live entries */
    int *slots;           /* -1 empty, -2 removed, else an entry */
    int nslots;
} IntMap;

void intmap_init(IntMap *m);
void intmap_free(IntMap *m);
MapVal *intmap_get(const IntMap *m, int64_t key); /* NULL when absent */
void intmap_put(IntMap *m, int64_t key, MapVal val);
bool intmap_remove(IntMap *m, int64_t key);

typedef struct {
    char *key; /* own copy */
    uint64_t hash;
    MapVal val;
    bool live;
} StrMapEntry;

typedef struct {
    StrMapEntry *entries;
    int len;
    int cap;
    int count;
    int *slots;
    int nslots;
} StrMap;

void strmap_init(StrMap *m);
void strmap_free(StrMap *m);
MapVal *strmap_get(const StrMap *m, const char *key);
void strmap_put(StrMap *m, const char *key, MapVal val);
bool strmap_remove(StrMap *m, const char *key);

/* ---- stable merge sort; before(a, b) is true when item a must come before item b ---- */
typedef bool (*BeforeFn)(const void *a, const void *b, void *ctx);
void merge_sort(void *base, size_t n, size_t size, BeforeFn before, void *ctx);

#endif
