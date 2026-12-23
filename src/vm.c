// The dispatch loop of the bytecode interpreter (src/vm.rs makes the bytecode). In C for computed goto: every
// instruction jumps to the next one by itself, which branch predictors follow much better than one shared jump.
// Calls between bytecode functions stay in this loop. What is rare goes back to Rust through `fvm_env`.
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <math.h>
#include <stdlib.h>

typedef __int128 V;
typedef struct fvm_ins {
    uint8_t op, k;
    uint16_t a, b, c;
    int32_t i;
    uint32_t t;
} fvm_ins;
typedef struct fvm_code {
    const fvm_ins *ops;
    const uint32_t *lines;
    const V *consts;
    uint64_t frame, tidy;
    const void *rust;
} fvm_code;
typedef struct fvm_env fvm_env;
struct fvm_env {
    void *m;
    const fvm_code *const *codes;
    V *st;       // the registers of all calls, kept up to date by the functions below
    size_t len;
    int64_t depth;
    V (*ex)(fvm_env *e, const fvm_code *c, uint32_t idx, size_t base);
    int32_t (*stmt)(fvm_env *e, const fvm_code *c, uint32_t idx, size_t base);
    V (*call)(fvm_env *e, uint32_t f, size_t args);
    void (*grow)(fvm_env *e, size_t need);
    V (*slow)(fvm_env *e, const fvm_code *c, size_t pc, V a, V b);
    V ret; // the value of a `return` in a statement of the tree interpreter
    // Steps left before `refuel` is asked (the counter of the call, in its M): each call and each jump back
    // takes one. refuel gives more, or stops the call (limits of embedded programs, see embed.rs).
    int64_t *fuel;
    void (*refuel)(fvm_env *e, int64_t line);
    struct vm_frames *fr;
};

void tn_panic(int64_t code, int64_t line, int64_t a, int64_t b);
void *tn_mark(void);
void tn_objc_pool(void); // the autorelease pool of a region, after tn_mark (spec/modules/objc.md)
void tn_release(void *m);
// the regions of a program with `delete` (src/delete.rs)
int64_t tn_del_in(void);
void tn_del_out(int64_t i);
void tn_del_round(int64_t i);
int64_t tn_del_depth(void);
void *tn_append(void *s, int64_t own, void *x);
void *tn_alloc(int64_t n);
int64_t tn_hash64(int64_t k, int64_t s);
void *tn_arr_new(int64_t n, int64_t size, int64_t line);

// The same order as in vm.rs.
#define FVM_OPS(X) X(MOV) X(K) X(ZERO) X(ADDI) X(SUBI) X(MULI) X(ADDIK) X(ADDL) X(SUBL) X(MULL) X(ADDLK) X(MULADDL) \
    X(ANDL) X(ORL) X(XORL) X(ANDLK) X(SHRK) X(SHLK) X(ADDF) X(SUBF) X(MULF) X(DIVF) X(SLOW) X(CMPI) X(CMPIK) X(CMPF) \
    X(NOT) X(NEGI) X(NEGF) X(J) X(JZ) X(JNZ) X(JEQ) X(JNE) X(JLT) X(JLE) X(JGT) X(JGE) X(JEQK) X(JNEK) X(JLTK) X(JLEK) \
    X(JGTK) X(JGEK) X(JFEQ) X(JFNE) X(JFLT) X(JFLE) X(JFGT) X(JFGE) X(JFNEQ) X(JFNNE) X(JFNLT) X(JFNLE) X(JFNGT) X(JFNGE) \
    X(FOR) X(NEXT) X(LDF) X(LDF64) X(STF) X(STF64) X(LDX) X(LDX64) X(STX) X(STX64) X(LDB) X(LEN) X(SQRT) X(ITOF) \
    X(CALL) X(RET) X(RET0) X(EX) X(ST) X(MARK) X(REL) X(ADDFX) X(ADDFF) X(SUBFF) X(MULLK) \
    X(DIVL) X(REML) X(DIVI) X(REMI) X(DIVLK) X(REMLK) X(DIVIK) X(REMIK) X(NEW) X(NEWA) X(SETA) \
    X(ADDFRF) X(SUBFRF) X(MULFRF) X(DIVFRF) X(SUBFFR) X(DIVFFR) X(ADDFFF) X(SUBFFF) X(MULFFF) X(DIVFFF) X(MULADDF) X(JANDZ) X(JANDNZ) X(APPEND) X(TOINT) X(ROUNDF) X(HASH) X(JTAGNE) X(JTAGNE64) X(MOV2) X(STSTRIDE) X(FORFILTER) X(LIVE)
#define FVM_ENUM(n) O_##n,
enum { FVM_OPS(FVM_ENUM) O_COUNT };
int64_t fvm_nops(void) { return O_COUNT; }
_Static_assert(O_COUNT <= 128, "opcode + 128 marks a jump back (vm_loop.h)");

#define DEPTH 200000
#define FVM_OVERFLOW 217
enum { KI8, KU8, KI16, KU16, KI32, KU32, KF32, KI64, KU64, K128, KSTR };
static const size_t SIZE[] = {1, 1, 2, 2, 4, 4, 4, 8, 8, 16};

static inline double F(V v) { double d; uint64_t u = (uint64_t)v; memcpy(&d, &u, 8); return d; }
static inline V FV(double d) { uint64_t u; memcpy(&u, &d, 8); return (V)u; }
static inline V ld(int k, const char *p) {
    switch (k) {
    case KI8: { int8_t x; memcpy(&x, p, 1); return x; }
    case KU8: { uint8_t x; memcpy(&x, p, 1); return x; }
    case KI16: { int16_t x; memcpy(&x, p, 2); return x; }
    case KU16: { uint16_t x; memcpy(&x, p, 2); return x; }
    case KI32: { int32_t x; memcpy(&x, p, 4); return x; }
    case KU32: { uint32_t x; memcpy(&x, p, 4); return x; }
    case KF32: { float x; memcpy(&x, p, 4); return FV((double)x); }
    case KI64: { int64_t x; memcpy(&x, p, 8); return x; }
    case KU64: { uint64_t x; memcpy(&x, p, 8); return (V)x; }
    default: { V x; memcpy(&x, p, 16); return x; }
    }
}
static inline void st(int k, char *p, V v) {
    switch (k) {
    case KI8: case KU8: { uint8_t x = (uint8_t)v; memcpy(p, &x, 1); break; }
    case KI16: case KU16: { uint16_t x = (uint16_t)v; memcpy(p, &x, 2); break; }
    case KI32: case KU32: { uint32_t x = (uint32_t)v; memcpy(p, &x, 4); break; }
    case KF32: { float x = (float)F(v); memcpy(p, &x, 4); break; }
    case KI64: case KU64: { uint64_t x = (uint64_t)v; memcpy(p, &x, 8); break; }
    default: memcpy(p, &v, 16);
    }
}
static inline int64_t LEN(V x) { return *(int32_t *)(uintptr_t)x; }
static inline char *DATA(V x) { return *(char **)((char *)(uintptr_t)x + 8); }
static inline char *P(V x) { return (char *)(uintptr_t)x; }

typedef struct {
    const fvm_code *c;
    const fvm_ins *ip; // the call
    size_t base;
    void *mark;
} frame;

// The callers of the bytecode functions that run: each thread has its own, as threads of `parallel` and `spawn` run
// bytecode at the same time, and so has each call from outside (M in src/interp.rs): a coroutine of an embedded program
// waits inside of its calls while others run on the same thread, and goes on on another one.
// fuel: the step counter while counted bytecode runs (vm_loop.h), in memory: in a register it costs more
typedef struct vm_frames { frame *frames; size_t cap, top; int64_t fuel; } vm_frames;
void fvm_frames_free(vm_frames *f) { free(f->frames); }

// how a function that is not only TIDY begins and ends; the register tidy >> 8 holds the number of its region, or how many there were
enum { TIDY = 1, TIDY_POOL = 2, TIDY_DEL = 4, TIDY_OUT = 8 };
static __attribute__((noinline)) void tidy_in(const fvm_code *c, V *r) {
    if (c->tidy & TIDY_POOL) tn_objc_pool();
    if (c->tidy & TIDY_DEL) r[c->tidy >> 8] = tn_del_in();
    if (c->tidy & TIDY_OUT) r[c->tidy >> 8] = tn_del_depth();
}
static __attribute__((noinline)) void tidy_out(const fvm_code *c, const V *r, void *mark) {
    if (c->tidy & TIDY) tn_release(mark);
    if (c->tidy & (TIDY_DEL | TIDY_OUT)) tn_del_out((int64_t)r[c->tidy >> 8]);
}
#define TIDY_END() do { if (c->tidy == TIDY) tn_release(mark); else if (c->tidy) tidy_out(c, r, mark); } while (0)
// a round or the end of a loop that frees: see I::Rel in vm.rs
enum { REL_POOL = 1, REL_ROUND = 2, REL_OUT = 4 };
static __attribute__((noinline)) void rel_more(int what, V m) {
    int64_t i = (int64_t)(m >> 64);
    if (what & REL_POOL) tn_objc_pool();
    if (what & REL_ROUND) tn_del_round(i);
    if (what & REL_OUT) tn_del_out(i);
}
__attribute__((noinline, cold)) static void fail(int64_t code, int64_t line, int64_t a, int64_t b) { tn_panic(code, line, a, b); }

#define FVM_NAME fvm_exec
#define FVM_COUNTED 0
#include "vm_loop.h"
#undef FVM_NAME
#undef FVM_COUNTED
#define FVM_NAME fvm_exec_counted
#define FVM_COUNTED 1
#include "vm_loop.h"

#ifdef __wasi__
// wasm32 (the playground): Rust does not unwind there, so a `match` inside an expression leaves with longjmp
// (fn caught in interp.rs).
#include <setjmp.h>
typedef struct fvm_leave_to { jmp_buf b; struct fvm_leave_to *up; } fvm_leave_to;
static fvm_leave_to *fvm_leaves;
// Runs f(a); 1 if it left by fvm_leave.
int32_t fvm_try(void (*f)(void *), void *a) {
    fvm_leave_to l;
    l.up = fvm_leaves;
    fvm_leaves = &l;
    int32_t left = 1;
    if (setjmp(l.b) == 0) { f(a); left = 0; }
    fvm_leaves = l.up;
    return left;
}
_Noreturn void fvm_leave(void) { longjmp(fvm_leaves->b, 1); }
#endif

// ---- for src/profile.c: the frames of the profiled call, read while its thread is stopped
int fprof_get(uint64_t a, void *v, size_t n);
// Innermost first, two numbers each: the code that makes a call, and the function it calls.
int64_t fvm_frames(const void *vm, uint64_t *out, int64_t cap, int64_t *cut) {
    const vm_frames *t = vm;
    const frame *f = t->frames;
    int64_t n = 0;
    // frames may be on their way to a larger array now: every read is checked
    for (size_t i = t->top; f && i-- > 0;) {
        frame x;
        uint32_t callee;
        if (n + 2 > cap) { *cut = 1; break; }
        if (!fprof_get((uint64_t)(uintptr_t)&f[i], &x, sizeof x) || !fprof_get((uint64_t)(uintptr_t)&x.ip->t, &callee, sizeof callee)) break;
        out[n++] = (uint64_t)(uintptr_t)x.c;
        out[n++] = callee;
    }
    return n;
}
