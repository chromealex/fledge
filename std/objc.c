// C side of the standard module `objc` (std/objc.fdg): Objective-C blocks made from Fledge function values, and
// messages that return a struct, which `extern fn` cannot express. Everything else (objc_msgSend, classes,
// selectors, retain and release) is called from Fledge directly with `extern fn`.
// The runtime library is linked without libobjc, so the few runtime symbols used here are looked up by name.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if defined(__APPLE__)
#include <dlfcn.h>
#endif

// A block as clang lays it out (https://clang.llvm.org/docs/Block-ABI-Apple.html), with one captured word: the
// Fledge function value. Its invoke function is the same for every signature: it is called as
// invoke(block, a, b, ...) and calls the function value as code(f, a, b, ...), so it only puts f where the block
// was and jumps. Floats, further arguments and the result are untouched.
struct fdg_objc_desc {
    unsigned long reserved, size;
};
struct fdg_objc_block {
    void *isa;
    int flags, reserved;
    void *invoke;
    struct fdg_objc_desc *desc;
    void *fn;
};
static struct fdg_objc_desc fdg_objc_desc = {0, sizeof(struct fdg_objc_block)};

#if defined(__APPLE__) && (defined(__aarch64__) || defined(__x86_64__))
static __attribute__((naked)) void fdg_objc_invoke(void) {
#if defined(__aarch64__)
    __asm__ volatile("ldr x0, [x0, #32]\n"   // the function value, after isa, flags, invoke and desc
                     "ldr x16, [x0]\n"       // its code
                     "br x16\n");
#else
    __asm__ volatile("movq 32(%rdi), %rdi\n"
                     "jmpq *(%rdi)\n");
#endif
}
static void *fdg_objc_fn(const char *name) { return dlsym(RTLD_DEFAULT, name); }
#define FDG_OBJC 1
#else
#define FDG_OBJC 0
#endif

// A heap block that calls f, with one reference, which an autorelease pool gives back: the API that keeps the
// block copies it, as for blocks of Objective-C. Released for the last time, the block is freed (not f).
void *fdg_objc_block(void *f) {
#if FDG_OBJC
    static void *isa, *(*autorelease)(void *);
    if (!isa) {
        isa = fdg_objc_fn("_NSConcreteMallocBlock");
        autorelease = (void *(*)(void *))fdg_objc_fn("objc_autorelease");
    }
    struct fdg_objc_block *b = calloc(1, sizeof *b);
    b->isa = isa;
    b->flags = (1 << 24) | 2; // BLOCK_NEEDS_FREE, one reference
    b->invoke = (void *)fdg_objc_invoke;
    b->desc = &fdg_objc_desc;
    b->fn = f;
    return autorelease(b);
#else
    (void)f;
    return 0;
#endif
}

// The selector of a name, given as the bytes of a Fledge str (not zero-terminated). Selectors are cached by the
// address of the bytes, which is the same each time for a literal in the program; the name is compared too, so a
// str at a reused address is never mistaken. Threads may race on an entry: each reads one pointer and checks it.
void *fdg_objc_sel(const char *s, int64_t n) {
#if FDG_OBJC
    static void *(*reg)(const char *);
    static const char *(*name)(void *);
    static struct { const char *at; void *sel; } cache[512];
    if (!reg) {
        name = (const char *(*)(void *))fdg_objc_fn("sel_getName");
        reg = (void *(*)(const char *))fdg_objc_fn("sel_registerName");
    }
    size_t h = ((uintptr_t)s >> 3 ^ (uintptr_t)s >> 12) & 511;
    void *sel = __atomic_load_n(&cache[h].sel, __ATOMIC_ACQUIRE);
    if (sel && __atomic_load_n(&cache[h].at, __ATOMIC_RELAXED) == s) {
        const char *k = name(sel);
        if (memcmp(k, s, (size_t)n) == 0 && k[n] == 0) return sel;
    }
    char b[256], *c = n < 256 ? b : malloc((size_t)n + 1);
    memcpy(c, s, (size_t)n);
    c[n] = 0;
    sel = reg(c);
    if (c != b) free(c);
    __atomic_store_n(&cache[h].at, s, __ATOMIC_RELAXED);
    __atomic_store_n(&cache[h].sel, sel, __ATOMIC_RELEASE);
    return sel;
#else
    (void)s, (void)n;
    return 0;
#endif
}
// The selector of a literal of the program, kept by its address: literals are made once and never freed, so the
// address stands for the name (as a selector reference of clang does). An open table that only grows; a
// reader takes no lock. A full table falls back to fdg_objc_sel.
#define FDG_OBJC_LITS 8192
void *fdg_objc_sel_lit(const char *s, int64_t n) {
#if FDG_OBJC
    static struct { const char *at; void *sel; } t[FDG_OBJC_LITS];
    static int used;
    static int lock;
    size_t h = (size_t)(((uintptr_t)s * 0x9E3779B97F4A7C15ull) >> 51);
    for (int k = 0; k < 64; k++, h = (h + 1) & (FDG_OBJC_LITS - 1)) {
        const char *at = __atomic_load_n(&t[h].at, __ATOMIC_ACQUIRE);
        if (at == s) return t[h].sel;
        if (!at) {
            void *sel = fdg_objc_sel(s, n);
            while (__atomic_exchange_n(&lock, 1, __ATOMIC_ACQUIRE)) {}
            // another thread may have taken this slot meanwhile: then look on
            if (!t[h].at && used < FDG_OBJC_LITS / 2) {
                t[h].sel = sel;
                __atomic_store_n(&t[h].at, s, __ATOMIC_RELEASE);
                used++;
                __atomic_store_n(&lock, 0, __ATOMIC_RELEASE);
                return sel;
            }
            int full = used >= FDG_OBJC_LITS / 2;
            __atomic_store_n(&lock, 0, __ATOMIC_RELEASE);
            if (full) return sel;
            if (__atomic_load_n(&t[h].at, __ATOMIC_ACQUIRE) == s) return t[h].sel;
        }
    }
    return fdg_objc_sel(s, n);
#else
    (void)s, (void)n;
    return 0;
#endif
}
_Bool fdg_objc_is_null(const void *p) { return p == 0; }
// The address of an object as a number, as a key of a Fledge map.
int64_t fdg_objc_key(void *o) { return (int64_t)(intptr_t)o; }

// Messages whose result is a struct: the C compiler knows how the platform returns it (registers, or memory the
// caller gives). The fields go to `out`, an array that Fledge made. The arguments are integers or pointers;
// unused ones are ignored by the method.
#if FDG_OBJC
typedef struct { double v[2]; } fdg_objc_d2;
typedef struct { double v[4]; } fdg_objc_d4;
typedef struct { uint64_t v[2]; } fdg_objc_u2;
typedef struct { uint64_t v[3]; } fdg_objc_u3;
typedef struct { uint64_t v[4]; } fdg_objc_u4;
typedef struct { uint64_t v[6]; } fdg_objc_u6;
static void *fdg_objc_send(void) {
    static void *f;
    if (!f) f = fdg_objc_fn("objc_msgSend");
    return f;
}
#if defined(__x86_64__)
// x86-64 returns structs of more than 16 bytes through objc_msgSend_stret
static void *fdg_objc_send_big(void) {
    static void *f;
    if (!f) f = fdg_objc_fn("objc_msgSend_stret");
    return f;
}
#else
#define fdg_objc_send_big fdg_objc_send
#endif
#define FDG_OBJC_RET(T, SEND)                                                                  \
    T r = ((T(*)(void *, void *, uint64_t, uint64_t))SEND())(o, s, a, b);                      \
    memcpy(out, r.v, sizeof r.v);
void fdg_objc_ret_d2(double *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_d2, fdg_objc_send) }
void fdg_objc_ret_d4(double *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_d4, fdg_objc_send_big) }
void fdg_objc_ret_u2(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_u2, fdg_objc_send) }
void fdg_objc_ret_u3(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_u3, fdg_objc_send_big) }
void fdg_objc_ret_u4(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_u4, fdg_objc_send_big) }
void fdg_objc_ret_u6(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { FDG_OBJC_RET(fdg_objc_u6, fdg_objc_send_big) }
#else
void fdg_objc_ret_d2(double *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
void fdg_objc_ret_d4(double *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
void fdg_objc_ret_u2(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
void fdg_objc_ret_u3(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
void fdg_objc_ret_u4(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
void fdg_objc_ret_u6(uint64_t *out, void *o, void *s, uint64_t a, uint64_t b) { (void)out, (void)o, (void)s, (void)a, (void)b; }
#endif
