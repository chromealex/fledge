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
// fdg: inline
// (src/inline.rs) the small functions, such as the readers of a struct result, are inlined in a release build; the
// copies in each unit keep their own caches and share the variables marked FDG_OBJC_SHARED
#if defined(TN_UNIT) && !defined(FDG_HOME)
#define FDG_OBJC_SHARED extern
#else
#define FDG_OBJC_SHARED
#endif

// A block as clang lays it out (https://clang.llvm.org/docs/Block-ABI-Apple.html), with one captured word: the
// Fledge function value. Its invoke function is the same for every signature: it is called as
// invoke(block, a, b, ...) and calls the function value as code(f, a, b, ...), so it puts f where the block was
// and jumps. Floats, further arguments and the result are untouched.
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
//
// Around the call it changes to an arena for callbacks and back (tn_cb_enter in src/runtime.c): C may call while any
// region of Fledge code is open, and what the function keeps must not end with that region. The stack stays as the
// caller made it, for arguments on it, so the return address waits in the runtime and 1: is returned to instead.
void tn_cb_enter(void *fn, void *ret);
void *tn_cb_leave(void *result);
#if defined(TN_UNIT) && !defined(FDG_HOME)
extern void (*fledge_cb_enter)(void *, void *);
extern void *(*fledge_cb_leave)(void *);
#else
void (*fledge_cb_enter)(void *, void *) = tn_cb_enter;
void *(*fledge_cb_leave)(void *) = tn_cb_leave;
#endif
static __attribute__((naked)) void fdg_objc_invoke(void) {
#if defined(__aarch64__)
    __asm__ volatile("ldr x0, [x0, #32]\n"   // the function value, after isa, flags, invoke and desc
                     "stp x29, x30, [sp, #-208]!\n"
                     "mov x29, sp\n"
                     "stp x0, x1, [sp, #16]\n"
                     "stp x2, x3, [sp, #32]\n"
                     "stp x4, x5, [sp, #48]\n"
                     "stp x6, x7, [sp, #64]\n"
                     "stp q0, q1, [sp, #80]\n"
                     "stp q2, q3, [sp, #112]\n"
                     "stp q4, q5, [sp, #144]\n"
                     "stp q6, q7, [sp, #176]\n"
                     "mov x1, x30\n"
                     "adrp x16, _fledge_cb_enter@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_cb_enter@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "blr x16\n"
                     "ldp x0, x1, [sp, #16]\n"
                     "ldp x2, x3, [sp, #32]\n"
                     "ldp x4, x5, [sp, #48]\n"
                     "ldp x6, x7, [sp, #64]\n"
                     "ldp q0, q1, [sp, #80]\n"
                     "ldp q2, q3, [sp, #112]\n"
                     "ldp q4, q5, [sp, #144]\n"
                     "ldp q6, q7, [sp, #176]\n"
                     "ldp x29, x30, [sp], #208\n"
                     "adr x30, 1f\n"
                     "ldr x16, [x0]\n"       // its code
                     "br x16\n"
                     "1:\n"
                     "stp x0, x1, [sp, #-80]!\n"
                     "stp q0, q1, [sp, #16]\n"
                     "stp q2, q3, [sp, #48]\n"
                     "adrp x16, _fledge_cb_leave@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_cb_leave@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "blr x16\n"
                     "mov x30, x0\n"
                     "ldp q0, q1, [sp, #16]\n"
                     "ldp q2, q3, [sp, #48]\n"
                     "ldp x0, x1, [sp], #80\n"
                     "ret\n");
#else
    __asm__ volatile("movq 32(%rdi), %rdi\n"
                     "pushq %rdi\n"
                     "pushq %rsi\n"
                     "pushq %rdx\n"
                     "pushq %rcx\n"
                     "pushq %r8\n"
                     "pushq %r9\n"
                     "subq $136, %rsp\n"
                     "movups %xmm0, (%rsp)\n"
                     "movups %xmm1, 16(%rsp)\n"
                     "movups %xmm2, 32(%rsp)\n"
                     "movups %xmm3, 48(%rsp)\n"
                     "movups %xmm4, 64(%rsp)\n"
                     "movups %xmm5, 80(%rsp)\n"
                     "movups %xmm6, 96(%rsp)\n"
                     "movups %xmm7, 112(%rsp)\n"
                     "movq 184(%rsp), %rsi\n" // the return address
                     "movq _fledge_cb_enter@GOTPCREL(%rip), %rax\n"
                     "callq *(%rax)\n"
                     "movups (%rsp), %xmm0\n"
                     "movups 16(%rsp), %xmm1\n"
                     "movups 32(%rsp), %xmm2\n"
                     "movups 48(%rsp), %xmm3\n"
                     "movups 64(%rsp), %xmm4\n"
                     "movups 80(%rsp), %xmm5\n"
                     "movups 96(%rsp), %xmm6\n"
                     "movups 112(%rsp), %xmm7\n"
                     "addq $136, %rsp\n"
                     "popq %r9\n"
                     "popq %r8\n"
                     "popq %rcx\n"
                     "popq %rdx\n"
                     "popq %rsi\n"
                     "popq %rdi\n"
                     "leaq 1f(%rip), %rax\n"
                     "movq %rax, (%rsp)\n"
                     "jmpq *(%rdi)\n"
                     "1:\n"
                     "subq $48, %rsp\n"
                     "movq %rax, (%rsp)\n"
                     "movq %rdx, 8(%rsp)\n"
                     "movups %xmm0, 16(%rsp)\n"
                     "movups %xmm1, 32(%rsp)\n"
                     "movq %rax, %rdi\n"
                     "movq _fledge_cb_leave@GOTPCREL(%rip), %rax\n"
                     "callq *(%rax)\n"
                     "movq %rax, %r11\n"
                     "movq (%rsp), %rax\n"
                     "movq 8(%rsp), %rdx\n"
                     "movups 16(%rsp), %xmm0\n"
                     "movups 32(%rsp), %xmm1\n"
                     "addq $48, %rsp\n"
                     "jmpq *%r11\n");
#endif
}
static void *fdg_objc_fn(const char *name) { return dlsym(RTLD_DEFAULT, name); }
#define FDG_OBJC 1
// objc_msgSend (and objc_msgSend_stret on x86-64) for the helpers below; set with the first selector, which every
// message needs first (fdg_objc_sel). The runtime library is linked without libobjc, so they are not named here.
FDG_OBJC_SHARED void *fledge_objc_send, *fledge_objc_send_stret, *fledge_objc_claim;
#endif
// (FDG_OBJC is undefined, so 0, on other systems)
#if FDG_OBJC
int tn_once(int *state); // src/runtime.c
void tn_once_end(int *state, int ok);
// the functions and the class that the helpers below need, found on the first use
static void *(*fdg_objc_reg)(const char *);
static const char *(*fdg_objc_name)(void *);
static void *fdg_objc_malloc_block, *fdg_objc_retain_sel;
static void fdg_objc_ready(void) {
    static int once;
    if (!tn_once(&once)) return;
    fledge_objc_send = fdg_objc_fn("objc_msgSend");
    fledge_objc_claim = fdg_objc_fn("objc_retainAutoreleasedReturnValue");
#if defined(__x86_64__)
    fledge_objc_send_stret = fdg_objc_fn("objc_msgSend_stret");
#endif
    fdg_objc_reg = (void *(*)(const char *))fdg_objc_fn("sel_registerName");
    fdg_objc_name = (const char *(*)(void *))fdg_objc_fn("sel_getName");
    fdg_objc_malloc_block = fdg_objc_fn("_NSConcreteMallocBlock");
    fdg_objc_retain_sel = fdg_objc_reg("retainCount");
    tn_once_end(&once, 1);
}
#endif

// Messages whose result is a struct (tools/objc_bindgen.py). `extern fn` returns one value, so these helpers put
// the registers of the result into an array that Fledge made, whose address the binding passes as the last
// integer argument of its declaration, padded so that it lands in a register the method does not read (x7 on
// arm64, r9 on x86-64). They take no stack arguments.
// fdg_objc_msg_regs: the result registers: x0, x1, d0..d3 (arm64); rax, rdx, xmm0, xmm1 (x86-64), one u64 each.
void fdg_objc_msg_regs(void) __attribute__((naked));
// fdg_objc_msg_mem (arm64): a result in memory, which arm64 writes through x8: the array is the struct.
void fdg_objc_msg_mem(void) __attribute__((naked));
// fdg_objc_msg_stret (x86-64): objc_msgSend_stret, whose first argument is the array to write.
void fdg_objc_msg_stret(void) __attribute__((naked));
// fdg_objc_msg_claim: a message whose result is an object the caller does not own (+0), taken over as ARC does: the
// marker after the call (mov x29, x29 on arm64; mov %rax, %rdi on x86-64) lets objc_autoreleaseReturnValue in the
// method hand the object over instead of putting it in the autorelease pool, and objc_retainAutoreleasedReturnValue
// takes it, +1 (objc.own). Without the hand-over it is an ordinary retain. No stack arguments.
void fdg_objc_msg_claim(void) __attribute__((naked));
#if FDG_OBJC && defined(__aarch64__)
void fdg_objc_msg_regs(void) {
    __asm__ volatile("stp x29, x30, [sp, #-32]!\n"
                     "mov x29, sp\n"
                     "str x7, [sp, #16]\n"
                     "adrp x16, _fledge_objc_send@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_objc_send@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "blr x16\n"
                     "ldr x9, [sp, #16]\n"
                     "stp x0, x1, [x9]\n"
                     "stp d0, d1, [x9, #16]\n"
                     "stp d2, d3, [x9, #32]\n"
                     "ldp x29, x30, [sp], #32\n"
                     "ret\n");
}
void fdg_objc_msg_mem(void) {
    __asm__ volatile("mov x8, x7\n"
                     "adrp x16, _fledge_objc_send@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_objc_send@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "br x16\n");
}
void fdg_objc_msg_stret(void) { __asm__ volatile("brk #1\n"); }
void fdg_objc_msg_claim(void) {
    __asm__ volatile("stp x29, x30, [sp, #-16]!\n"
                     "mov x29, sp\n"
                     "adrp x16, _fledge_objc_send@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_objc_send@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "blr x16\n"
                     "mov x29, x29\n"
                     "adrp x16, _fledge_objc_claim@GOTPAGE\n"
                     "ldr x16, [x16, _fledge_objc_claim@GOTPAGEOFF]\n"
                     "ldr x16, [x16]\n"
                     "blr x16\n"
                     "ldp x29, x30, [sp], #16\n"
                     "ret\n");
}
#elif FDG_OBJC && defined(__x86_64__)
void fdg_objc_msg_regs(void) {
    __asm__ volatile("pushq %rbp\n"
                     "movq %rsp, %rbp\n"
                     "pushq %r9\n"
                     "subq $8, %rsp\n"
                     "movq _fledge_objc_send@GOTPCREL(%rip), %r11\n"
                     "callq *(%r11)\n"
                     "movq -8(%rbp), %r9\n"
                     "movq %rax, (%r9)\n"
                     "movq %rdx, 8(%r9)\n"
                     "movsd %xmm0, 16(%r9)\n"
                     "movsd %xmm1, 24(%r9)\n"
                     "leave\n"
                     "retq\n");
}
void fdg_objc_msg_mem(void) { __asm__ volatile("ud2\n"); }
void fdg_objc_msg_stret(void) {
    __asm__ volatile("movq _fledge_objc_send_stret@GOTPCREL(%rip), %r11\n"
                     "jmpq *(%r11)\n");
}
void fdg_objc_msg_claim(void) {
    __asm__ volatile("pushq %rbp\n"
                     "movq %rsp, %rbp\n"
                     "movq _fledge_objc_send@GOTPCREL(%rip), %r11\n"
                     "callq *(%r11)\n"
                     "movq %rax, %rdi\n"
                     "movq _fledge_objc_claim@GOTPCREL(%rip), %r11\n"
                     "callq *(%r11)\n"
                     "popq %rbp\n"
                     "retq\n");
}
#else
void fdg_objc_msg_regs(void) {}
void fdg_objc_msg_mem(void) {}
void fdg_objc_msg_stret(void) {}
void fdg_objc_msg_claim(void) {}
#endif
// The words of a struct result, for fdg_objc_msg_* to write without an array made for each call: the binding
// passes fdg_objc_out() where it passed the array, and reads the fields right after the call, before anything else
// of this thread can send a message.
static _Thread_local uint64_t fdg_objc_out_w[16];
void *fdg_objc_out(void) { return fdg_objc_out_w; }
// word i of out (the address that fdg_objc_out gave, read once for each call: an access of a thread-local costs a call
// on macOS), as u64, f64, or the f32 in half h
uint64_t fdg_objc_word(const void *out, int64_t i) {
    uint64_t w;
    memcpy(&w, (const uint64_t *)out + (i & 15), 8);
    return w;
}
double fdg_objc_word_f64(const void *out, int64_t i) {
    double d;
    memcpy(&d, (const uint64_t *)out + (i & 15), 8);
    return d;
}
float fdg_objc_word_f32(const void *out, int64_t i, int64_t h) {
    float f;
    memcpy(&f, (const char *)((const uint64_t *)out + (i & 15)) + 4 * (h & 1), 4);
    return f;
}
// A field of a struct result, from the array of fdg_objc_msg_*: the f64 in word i, the f32 in half h of word i.
double fdg_objc_f64_at(const uint64_t *w, int64_t i) {
    double d;
    memcpy(&d, w + i, 8);
    return d;
}
float fdg_objc_f32_at(const uint64_t *w, int64_t i, int64_t h) {
    float f;
    memcpy(&f, (const char *)(w + i) + 4 * h, 4);
    return f;
}
#ifndef FDG_OBJC
#define FDG_OBJC 0
#endif

// The runtime keeps objects of Fledge values (objc.id) by records in the arena of their region (src/runtime.c).
void *tn_objc_take(void *o, int64_t own);
void *tn_objc_push(void);
void tn_objc_pop(void *t);

// A heap block that calls f, owned by the current region (an objc.id): the API that keeps the block copies it,
// as for blocks of Objective-C. Released for the last time, the block is freed (not f).
void *fdg_objc_block(void *f) {
#if FDG_OBJC
    fdg_objc_ready();
    struct fdg_objc_block *b = calloc(1, sizeof *b);
    b->isa = fdg_objc_malloc_block;
    b->flags = (1 << 24) | 2; // BLOCK_NEEDS_FREE, one reference
    b->invoke = (void *)fdg_objc_invoke;
    b->desc = &fdg_objc_desc;
    b->fn = f;
    return tn_objc_take(b, 1);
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
    static struct { const char *at; void *sel; } cache[512];
    fdg_objc_ready();
    size_t h = ((uintptr_t)s >> 3 ^ (uintptr_t)s >> 12) & 511;
    void *sel = __atomic_load_n(&cache[h].sel, __ATOMIC_ACQUIRE);
    if (sel && __atomic_load_n(&cache[h].at, __ATOMIC_RELAXED) == s) {
        const char *k = fdg_objc_name(sel);
        if (strncmp(k, s, (size_t)n) == 0 && k[n] == 0) return sel;
    }
    char b[256], *c = n < 256 ? b : malloc((size_t)n + 1);
    memcpy(c, s, (size_t)n);
    c[n] = 0;
    sel = fdg_objc_reg(c);
    if (c != b) free(c);
    __atomic_store_n(&cache[h].at, s, __ATOMIC_RELAXED);
    __atomic_store_n(&cache[h].sel, sel, __ATOMIC_RELEASE);
    return sel;
#else
    (void)s, (void)n;
    return 0;
#endif
}
// The selector of a literal of the program, kept by its address (as a selector reference of clang does). The name is
// compared too: fledge_free frees the literals of an embedded program, and a later one may have another name there.
// An open table that only grows; a reader takes no lock. A full table falls back to fdg_objc_sel, and so does a name at
// a reused address.
#define FDG_OBJC_LITS 8192
void *fdg_objc_sel_lit(const char *s, int64_t n) {
#if FDG_OBJC
    static struct { const char *at; void *sel; } t[FDG_OBJC_LITS];
    static int used;
    static int lock;
    size_t h = (size_t)(((uintptr_t)s * 0x9E3779B97F4A7C15ull) >> 51);
    for (int k = 0; k < 64; k++, h = (h + 1) & (FDG_OBJC_LITS - 1)) {
        const char *at = __atomic_load_n(&t[h].at, __ATOMIC_ACQUIRE);
        if (at == s) {
            const char *name = fdg_objc_name(t[h].sel);
            return strncmp(name, s, (size_t)n) == 0 && name[n] == 0 ? t[h].sel : fdg_objc_sel(s, n);
        }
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
            if (__atomic_load_n(&t[h].at, __ATOMIC_ACQUIRE) == s) return sel;
        }
    }
    return fdg_objc_sel(s, n);
#else
    (void)s, (void)n;
    return 0;
#endif
}
_Bool fdg_objc_is_null(const void *p) { return p == 0; }
// objc.id (spec/modules/objc.md): a result the caller does not own gets a reference of the region, one it owns is given
void *fdg_objc_take(void *o) { return tn_objc_take(o, 0); }
void *fdg_objc_own(void *o) { return tn_objc_take(o, 1); }
void *fdg_objc_nil(void) { return 0; }
_Bool fdg_objc_is_nil(const void *o) { return o == 0; }
void *fdg_objc_raw(void *o) { return o; }
void *fdg_objc_pool(void) { return tn_objc_push(); }
void fdg_objc_drain(void *p) { tn_objc_pop(p); }
int64_t fdg_objc_retain_count(void *o) {
#if FDG_OBJC
    fdg_objc_ready();
    return o ? ((int64_t(*)(void *, void *))fledge_objc_send)(o, fdg_objc_retain_sel) : 0;
#else
    (void)o;
    return 0;
#endif
}
// The method family of a selector, by the rules of ARC: 1 for alloc, new, copy and mutableCopy (the result is
// +1), 2 for init (it consumes the receiver and gives +1), else 0. A family word ends the name or is followed by
// a character that is not a small letter: "newBuffer" is in the family new, "newly" is not.
int32_t fdg_objc_family(const char *s, int64_t n) {
    static const char *const words[] = {"alloc", "new", "copy", "mutableCopy", "init"};
    while (n > 0 && *s == '_') s++, n--;
    for (int k = 0; k < 5; k++) {
        int64_t w = (int64_t)strlen(words[k]);
        if (n >= w && memcmp(s, words[k], (size_t)w) == 0 && (n == w || !(s[w] >= 'a' && s[w] <= 'z')))
            return k == 4 ? 2 : 1;
    }
    return 0;
}
// Does method `sel` of o give an object or a class? A method without a result leaves anything in the register of the
// result, so objc.send asks the runtime first. A method that o only forwards is known by its signature.
_Bool fdg_objc_gives(void *o, void *sel) {
#if FDG_OBJC
    static void *(*method)(void *, void *), *(*class_of)(void *);
    static const char *(*types)(void *);
    static void *(*send)(void *, void *, void *);
    static void *sig, *ret;
    if (!__atomic_load_n(&ret, __ATOMIC_ACQUIRE)) {
        void *(*reg)(const char *) = (void *(*)(const char *))fdg_objc_fn("sel_registerName");
        class_of = (void *(*)(void *))fdg_objc_fn("object_getClass");
        types = (const char *(*)(void *))fdg_objc_fn("method_getTypeEncoding");
        method = (void *(*)(void *, void *))fdg_objc_fn("class_getInstanceMethod");
        send = (void *(*)(void *, void *, void *))fdg_objc_fn("objc_msgSend");
        sig = reg("methodSignatureForSelector:");
        __atomic_store_n(&ret, reg("methodReturnType"), __ATOMIC_RELEASE);
    }
    if (!o) return 0;
    void *m = method(class_of(o), sel);
    const char *t = m ? types(m) : 0;
    if (!m && method(class_of(o), sig)) t = (const char *)send(send(o, sig, sel), ret, 0);
    while (t && *t && strchr("rnNoORVA", *t)) t++; // const, in, out, ...
    return t && (*t == '@' || *t == '#');
#else
    (void)o, (void)sel;
    return 0;
#endif
}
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
    fdg_objc_ready();
    return fledge_objc_send;
}
#if defined(__x86_64__)
// x86-64 returns structs of more than 16 bytes through objc_msgSend_stret
static void *fdg_objc_send_big(void) {
    fdg_objc_ready();
    return fledge_objc_send_stret;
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
