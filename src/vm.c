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
};

void tn_panic(int64_t code, int64_t line, int64_t a, int64_t b);
void *tn_mark(void);
void tn_release(void *m);
void *tn_append(void *s, int64_t own, void *x);
void *tn_alloc(int64_t n);
void *tn_arr_new(int64_t n, int64_t size, int64_t line);

// The same order as in vm.rs.
#define FVM_OPS(X) X(MOV) X(K) X(ZERO) X(ADDI) X(SUBI) X(MULI) X(ADDIK) X(ADDL) X(SUBL) X(MULL) X(ADDLK) X(MULADDL) \
    X(ANDL) X(ORL) X(XORL) X(ANDLK) X(SHRK) X(SHLK) X(ADDF) X(SUBF) X(MULF) X(DIVF) X(SLOW) X(CMPI) X(CMPIK) X(CMPF) \
    X(NOT) X(NEGI) X(NEGF) X(J) X(JZ) X(JNZ) X(JEQ) X(JNE) X(JLT) X(JLE) X(JGT) X(JGE) X(JEQK) X(JNEK) X(JLTK) X(JLEK) \
    X(JGTK) X(JGEK) X(JFEQ) X(JFNE) X(JFLT) X(JFLE) X(JFGT) X(JFGE) X(JFNEQ) X(JFNNE) X(JFNLT) X(JFNLE) X(JFNGT) X(JFNGE) \
    X(FOR) X(NEXT) X(LDF) X(LDF64) X(STF) X(STF64) X(LDX) X(LDX64) X(STX) X(STX64) X(LDB) X(LEN) X(SQRT) X(ITOF) \
    X(CALL) X(RET) X(RET0) X(EX) X(ST) X(MARK) X(REL) X(ADDFX) X(ADDFF) X(SUBFF) X(MULLK) \
    X(DIVL) X(REML) X(DIVI) X(REMI) X(DIVLK) X(REMLK) X(DIVIK) X(REMIK) X(NEW) X(NEWA) X(SETA) \
    X(ADDFRF) X(SUBFRF) X(MULFRF) X(DIVFRF) X(SUBFFR) X(DIVFFR) X(ADDFFF) X(SUBFFF) X(MULFFF) X(DIVFFF) X(MULADDF) X(JANDZ) X(JANDNZ) X(APPEND) X(TOINT) X(ROUNDF)
#define FVM_ENUM(n) O_##n,
enum { FVM_OPS(FVM_ENUM) O_COUNT };
int64_t fvm_nops(void) { return O_COUNT; }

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

// The callers of the bytecode functions that run, per thread: threads of `parallel` and `spawn` run bytecode
// at the same time.
typedef struct { frame *frames; size_t cap, top; } vm_frames;
static __thread vm_frames vm_fr;
// Per-thread bytecode dispatch budget; UINT64_MAX means unlimited.
static __thread uint64_t vm_fuel = UINT64_MAX;
static __thread uint64_t vm_profile_count;
static __thread int vm_profile_on;
static __thread uint64_t *vm_function_counts;
static __thread size_t vm_function_count_len;
static __thread void (*vm_function_event)(void *, size_t, int);
static __thread void *vm_function_event_ctx;
void fvm_function_events(void (*event)(void *, size_t, int), void *ctx) {
    vm_function_event = event; vm_function_event_ctx = ctx;
}
void fvm_get_function_events(void (**event)(void *, size_t, int), void **ctx) {
    *event = vm_function_event; *ctx = vm_function_event_ctx;
}
void fvm_function_leave(void) {
    if (vm_function_event) vm_function_event(vm_function_event_ctx, 0, 0);
}

void fvm_function_profile(uint64_t *counts, size_t len) {
    vm_function_counts = counts; vm_function_count_len = len;
}
void fvm_function_enter(size_t id) {
    if (vm_function_event) vm_function_event(vm_function_event_ctx, id, 1);
    if (vm_function_counts && id < vm_function_count_len && vm_function_counts[id] != UINT64_MAX)
        ++vm_function_counts[id];
}

void fvm_profile_begin(int enabled) { vm_profile_count = 0; vm_profile_on = enabled; }
uint64_t fvm_profile_end(void) { vm_profile_on = 0; return vm_profile_count; }
#define FVM_PROFILE_TICK() do { if (vm_profile_on && vm_profile_count != UINT64_MAX) ++vm_profile_count; } while (0)

// Optional host checkpoint, installed only for embedded execution.
static __thread int (*vm_stop)(void *);
static __thread void *vm_stop_ctx;
void fvm_set_stop(int (*check)(void *), void *ctx) { vm_stop = check; vm_stop_ctx = ctx; }

uint64_t fvm_swap_fuel(uint64_t fuel) { uint64_t old = vm_fuel; vm_fuel = fuel; return old; }
void fvm_tick_fuel(int64_t line) { FVM_PROFILE_TICK(); if (vm_stop && vm_stop(vm_stop_ctx)) tn_panic(219, line, 0, 0); if (vm_fuel != UINT64_MAX) { if (vm_fuel == 0) tn_panic(218, line, 0, 0); --vm_fuel; } }


__attribute__((noinline, cold)) static void fail(int64_t code, int64_t line, int64_t a, int64_t b) { tn_panic(code, line, a, b); }

// Run code c with registers from `base` on; gives its value.
V fvm_exec(fvm_env *e, const fvm_code *c, size_t base) {
    vm_frames *VF = &vm_fr; // read once: a thread-local costs a call on macOS
#define L(n) &&L_##n,
    static void *const lab[] = {FVM_OPS(L)};
#undef L
    const fvm_ins *ip = c->ops;
    V *r = e->st + base;
    void *mark = c->tidy ? tn_mark() : 0;
    if (e->depth <= 1) VF->top = 0; // the first call of a program or test: frames left by a runtime error are gone
    size_t first = VF->top; // frames from here on are calls inside this call of fvm_exec
    int64_t depth0 = e->depth;
    size_t limit = first + (size_t)(DEPTH - depth0); // calls may go this deep
#define DEPTH_NOW() (e->depth = depth0 + (int64_t)(VF->top - first))
#define LINE() ((int64_t)c->lines[ip - c->ops])
// Every instruction has its own jump to the next one: the empty asm with a number of its own (%=) keeps the
// compiler from merging them into one shared jump, which predicts badly.
#define NEXT() do { FVM_PROFILE_TICK(); if (vm_stop && vm_stop(vm_stop_ctx)) fail(219, LINE(), 0, 0); if (vm_fuel != UINT64_MAX) { if (vm_fuel == 0) fail(218, LINE(), 0, 0); --vm_fuel; } void *to_ = lab[ip->op]; __asm__ volatile("/* %= */" : "+r"(to_)); goto *to_; } while (0)
#define STEP() do { ip++; NEXT(); } while (0)
#define RELOAD() (r = e->st + base)
#define JUMP(cond) do { if (cond) { ip = c->ops + ip->t; NEXT(); } STEP(); } while (0)
    NEXT();
L_MOV: r[ip->a] = r[ip->b]; STEP();
L_K: r[ip->a] = c->consts[ip->t]; STEP();
L_ZERO: r[ip->a] = 0; STEP();
L_ADDI: { int32_t v; if (__builtin_add_overflow((int32_t)r[ip->b], (int32_t)r[ip->c], &v)) fail(FVM_OVERFLOW, LINE(), 0, 0); r[ip->a] = v; STEP(); }
L_SUBI: { int32_t v; if (__builtin_sub_overflow((int32_t)r[ip->b], (int32_t)r[ip->c], &v)) fail(FVM_OVERFLOW, LINE(), 0, 0); r[ip->a] = v; STEP(); }
L_MULI: { int32_t v; if (__builtin_mul_overflow((int32_t)r[ip->b], (int32_t)r[ip->c], &v)) fail(FVM_OVERFLOW, LINE(), 0, 0); r[ip->a] = v; STEP(); }
L_ADDIK: { int32_t v; if (__builtin_add_overflow((int32_t)r[ip->b], ip->i, &v)) fail(FVM_OVERFLOW, LINE(), 0, 0); r[ip->a] = v; STEP(); }
L_ADDL: r[ip->a] = (int64_t)((uint64_t)r[ip->b] + (uint64_t)r[ip->c]); STEP();
L_SUBL: r[ip->a] = (int64_t)((uint64_t)r[ip->b] - (uint64_t)r[ip->c]); STEP();
L_MULL: r[ip->a] = (int64_t)((uint64_t)r[ip->b] * (uint64_t)r[ip->c]); STEP();
L_MULLK: r[ip->a] = (int64_t)((uint64_t)r[ip->b] * (uint64_t)(int64_t)ip->i); STEP();
L_DIVL: L_REML: {
    int64_t x = (int64_t)r[ip->b], y = (int64_t)r[ip->c];
    if (y == 0) fail(2, LINE(), 0, 0);
    if (y == -1 && x == INT64_MIN) fail(3, LINE(), 0, 0);
    r[ip->a] = ip->op == O_DIVL ? x / y : x % y;
    STEP();
}
L_DIVI: L_REMI: {
    int32_t x = (int32_t)r[ip->b], y = (int32_t)r[ip->c];
    if (y == 0) fail(2, LINE(), 0, 0);
    if (y == -1 && x == INT32_MIN) fail(3, LINE(), 0, 0);
    r[ip->a] = ip->op == O_DIVI ? x / y : x % y;
    STEP();
}
// by a constant other than 0 and -1: nothing to check
L_DIVLK: r[ip->a] = (int64_t)r[ip->b] / ip->i; STEP();
L_REMLK: r[ip->a] = (int64_t)r[ip->b] % ip->i; STEP();
L_DIVIK: r[ip->a] = (int32_t)r[ip->b] / ip->i; STEP();
L_REMIK: r[ip->a] = (int32_t)r[ip->b] % ip->i; STEP();
L_NEW: r[ip->a] = (V)(uintptr_t)tn_alloc(ip->i); STEP();
L_NEWA: r[ip->a] = (V)(uintptr_t)tn_arr_new(ip->i, ip->t, LINE()); STEP();
L_SETA: st(ip->k, DATA(r[ip->a]) + (size_t)ip->i * SIZE[ip->k], r[ip->b]); STEP();
// float op with fields: RF register op field [c + i], FR field [c + i] op register b, FF field [b + lo] op field [c + hi]
#define FLD(x, off) ({ double d_; memcpy(&d_, P(r[x]) + (off), 8); d_; })
L_ADDFRF: r[ip->a] = FV(F(r[ip->b]) + FLD(ip->c, ip->i)); STEP();
L_SUBFRF: r[ip->a] = FV(F(r[ip->b]) - FLD(ip->c, ip->i)); STEP();
L_MULFRF: r[ip->a] = FV(F(r[ip->b]) * FLD(ip->c, ip->i)); STEP();
L_DIVFRF: r[ip->a] = FV(F(r[ip->b]) / FLD(ip->c, ip->i)); STEP();
L_SUBFFR: r[ip->a] = FV(FLD(ip->c, ip->i) - F(r[ip->b])); STEP();
L_DIVFFR: r[ip->a] = FV(FLD(ip->c, ip->i) / F(r[ip->b])); STEP();
L_ADDFFF: r[ip->a] = FV(FLD(ip->b, ip->i & 0xffff) + FLD(ip->c, (uint32_t)ip->i >> 16)); STEP();
L_SUBFFF: r[ip->a] = FV(FLD(ip->b, ip->i & 0xffff) - FLD(ip->c, (uint32_t)ip->i >> 16)); STEP();
L_MULFFF: r[ip->a] = FV(FLD(ip->b, ip->i & 0xffff) * FLD(ip->c, (uint32_t)ip->i >> 16)); STEP();
L_DIVFFF: r[ip->a] = FV(FLD(ip->b, ip->i & 0xffff) / FLD(ip->c, (uint32_t)ip->i >> 16)); STEP();
// rounded twice, as two instructions would be: vm.c is compiled with -ffp-contract=off
L_MULADDF: { double m_ = F(r[ip->b]) * F(r[ip->c]); r[ip->a] = FV(m_ + F(r[ip->i])); STEP(); }
L_JANDZ: JUMP((r[ip->a] & (V)ip->i) == 0);
L_JANDNZ: JUMP((r[ip->a] & (V)ip->i) != 0);
// text a += b, in place while register c is 1: nothing else refers to the text
L_APPEND: r[ip->a] = (V)(uintptr_t)tn_append(P(r[ip->a]), (int64_t)r[ip->c], P(r[ip->b])); r[ip->c] = 1; STEP();
// int(x) of a long: stop unless it fits
L_TOINT: { V v = r[ip->b]; if (v < INT32_MIN || v > INT32_MAX) fail(17, LINE(), (int64_t)v, 4); r[ip->a] = (int32_t)v; STEP(); }
L_ADDLK: r[ip->a] = (int64_t)((uint64_t)r[ip->b] + (uint64_t)(int64_t)ip->i); STEP();
L_MULADDL: r[ip->a] = (int64_t)((uint64_t)r[ip->b] * (uint64_t)r[ip->c] + (uint64_t)r[ip->i]); STEP();
L_ANDL: r[ip->a] = r[ip->b] & r[ip->c]; STEP();
L_ORL: r[ip->a] = r[ip->b] | r[ip->c]; STEP();
L_XORL: r[ip->a] = r[ip->b] ^ r[ip->c]; STEP();
L_ANDLK: r[ip->a] = r[ip->b] & (V)ip->i; STEP();
L_SHRK: r[ip->a] = ip->k ? (V)((int32_t)r[ip->b] >> (ip->i & 31)) : (V)((int64_t)r[ip->b] >> (ip->i & 63)); STEP();
L_SHLK: r[ip->a] = ip->k ? (V)(int32_t)((uint32_t)r[ip->b] << (ip->i & 31)) : (V)(int64_t)((uint64_t)r[ip->b] << (ip->i & 63)); STEP();
L_ADDF: r[ip->a] = FV(F(r[ip->b]) + F(r[ip->c])); STEP();
L_SUBF: r[ip->a] = FV(F(r[ip->b]) - F(r[ip->c])); STEP();
L_MULF: r[ip->a] = FV(F(r[ip->b]) * F(r[ip->c])); STEP();
L_DIVF: r[ip->a] = FV(F(r[ip->b]) / F(r[ip->c])); STEP();
L_SLOW: {
    DEPTH_NOW();
    V v = e->slow(e, c, (size_t)(ip - c->ops), r[ip->b], r[ip->c]);
    RELOAD();
    if (ip->k != 3) r[ip->a] = v;
    STEP();
}
#define ICMP(k, x, y) ((k) == 0 ? (x) == (y) : (k) == 1 ? (x) != (y) : (k) == 2 ? (x) < (y) : (k) == 3 ? (x) <= (y) : (k) == 4 ? (x) > (y) : (x) >= (y))
L_CMPI: r[ip->a] = ICMP(ip->k, r[ip->b], r[ip->c]); STEP();
L_CMPIK: r[ip->a] = ICMP(ip->k, r[ip->b], (V)ip->i); STEP();
L_CMPF: { double x = F(r[ip->b]), y = F(r[ip->c]); r[ip->a] = ICMP(ip->k, x, y); STEP(); }
L_NOT: r[ip->a] = r[ip->b] == 0; STEP();
L_NEGI: { int32_t v; if (__builtin_sub_overflow(0, (int32_t)r[ip->b], &v)) fail(FVM_OVERFLOW, LINE(), 0, 0); r[ip->a] = v; STEP(); }
L_NEGF: r[ip->a] = FV(-F(r[ip->b])); STEP();
L_J: ip = c->ops + ip->t; NEXT();
L_JZ: JUMP(r[ip->a] == 0);
L_JNZ: JUMP(r[ip->a] != 0);
L_JEQ: JUMP(r[ip->a] == r[ip->b]);
L_JNE: JUMP(r[ip->a] != r[ip->b]);
L_JLT: JUMP(r[ip->a] < r[ip->b]);
L_JLE: JUMP(r[ip->a] <= r[ip->b]);
L_JGT: JUMP(r[ip->a] > r[ip->b]);
L_JGE: JUMP(r[ip->a] >= r[ip->b]);
L_JEQK: JUMP(r[ip->a] == (V)ip->i);
L_JNEK: JUMP(r[ip->a] != (V)ip->i);
L_JLTK: JUMP(r[ip->a] < (V)ip->i);
L_JLEK: JUMP(r[ip->a] <= (V)ip->i);
L_JGTK: JUMP(r[ip->a] > (V)ip->i);
L_JGEK: JUMP(r[ip->a] >= (V)ip->i);
L_JFEQ: JUMP(F(r[ip->a]) == F(r[ip->b]));
L_JFNE: JUMP(F(r[ip->a]) != F(r[ip->b]));
L_JFLT: JUMP(F(r[ip->a]) < F(r[ip->b]));
L_JFLE: JUMP(F(r[ip->a]) <= F(r[ip->b]));
L_JFGT: JUMP(F(r[ip->a]) > F(r[ip->b]));
L_JFGE: JUMP(F(r[ip->a]) >= F(r[ip->b]));
L_JFNEQ: JUMP(!(F(r[ip->a]) == F(r[ip->b])));
L_JFNNE: JUMP(!(F(r[ip->a]) != F(r[ip->b])));
L_JFNLT: JUMP(!(F(r[ip->a]) < F(r[ip->b])));
L_JFNLE: JUMP(!(F(r[ip->a]) <= F(r[ip->b])));
L_JFNGT: JUMP(!(F(r[ip->a]) > F(r[ip->b])));
L_JFNGE: JUMP(!(F(r[ip->a]) >= F(r[ip->b])));
L_FOR: { V v = r[ip->a] + 1; r[ip->a] = v; JUMP(v < r[ip->b]); }
L_NEXT: {
    V a = r[ip->b], n = r[ip->c];
    if (n >= LEN(a)) { ip = c->ops + ip->t; NEXT(); }
    r[ip->a] = ip->k == KSTR ? (V)(uint8_t)P(a)[4 + (size_t)n] : ld(ip->k, DATA(a) + (size_t)n * SIZE[ip->k]);
    r[ip->c] = n + 1;
    STEP();
}
L_LDF: r[ip->a] = ld(ip->k, P(r[ip->b]) + ip->i); STEP();
L_LDF64: { uint64_t x; memcpy(&x, P(r[ip->b]) + ip->i, 8); r[ip->a] = (V)x; STEP(); }
L_STF: st(ip->k, P(r[ip->a]) + ip->i, r[ip->b]); STEP();
L_STF64: { uint64_t x = (uint64_t)r[ip->b]; memcpy(P(r[ip->a]) + ip->i, &x, 8); STEP(); }
#define ITEM(arr, idx, size) ({ V a_ = (arr), i_ = (idx); int64_t n_ = LEN(a_); \
    if ((unsigned __int128)i_ >= (unsigned __int128)n_) fail(1, LINE(), (int64_t)i_, n_); DATA(a_) + (size_t)i_ * (size); })
L_LDX: r[ip->a] = ld(ip->k, ITEM(r[ip->b], r[ip->c], SIZE[ip->k])); STEP();
L_LDX64: { uint64_t x; memcpy(&x, ITEM(r[ip->b], r[ip->c], 8), 8); r[ip->a] = (V)x; STEP(); }
L_STX: st(ip->k, ITEM(r[ip->a], r[ip->b], SIZE[ip->k]), r[ip->c]); STEP();
L_STX64: { uint64_t x = (uint64_t)r[ip->c]; memcpy(ITEM(r[ip->a], r[ip->b], 8), &x, 8); STEP(); }
L_ADDFX: { char *p = ITEM(r[ip->a], r[ip->b], 8); double x; memcpy(&x, p, 8); x += F(r[ip->c]); memcpy(p, &x, 8); STEP(); }
L_ADDFF: { char *p = P(r[ip->a]) + ip->i; double x; memcpy(&x, p, 8); x += F(r[ip->b]); memcpy(p, &x, 8); STEP(); }
L_SUBFF: { char *p = P(r[ip->a]) + ip->i; double x; memcpy(&x, p, 8); x -= F(r[ip->b]); memcpy(p, &x, 8); STEP(); }
L_LDB: {
    V s = r[ip->b], i = r[ip->c];
    int64_t n = LEN(s);
    if ((unsigned __int128)i >= (unsigned __int128)n) fail(1, LINE(), (int64_t)i, n);
    r[ip->a] = (uint8_t)P(s)[4 + (size_t)i];
    STEP();
}
L_LEN: r[ip->a] = LEN(r[ip->b]); STEP();
L_SQRT: r[ip->a] = FV(sqrt(F(r[ip->b]))); STEP();
L_ROUNDF: r[ip->a] = FV((double)(float)F(r[ip->b])); STEP();
L_ITOF: r[ip->a] = FV((double)(int64_t)r[ip->b]); STEP();
L_CALL: {
    const fvm_code *callee = e->codes[ip->t];
    if (!callee) {
        DEPTH_NOW();
        V v = e->call(e, ip->t, base + ip->b);
        RELOAD();
        r[ip->a] = v;
        STEP();
    }
    if (VF->top >= limit) fail(9, 0, 0, 0);
    fvm_function_enter(ip->t);
    if (VF->top == VF->cap) {
        VF->cap = VF->cap ? VF->cap * 2 : 1024;
        VF->frames = realloc(VF->frames, VF->cap * sizeof(frame));
    }
    VF->frames[VF->top++] = (frame){c, ip, base, mark};
    base += ip->b;
    if (base + callee->frame > e->len) e->grow(e, base + callee->frame);
    RELOAD();
    c = callee;
    mark = c->tidy ? tn_mark() : 0;
    ip = c->ops;
    NEXT();
}
L_RET0:
L_RET: {
    V v = ip->op == O_RET ? r[ip->a] : 0;
    if (c->tidy) tn_release(mark);
    if (VF->top == first) return v;
    fvm_function_leave();
    frame f = VF->frames[--VF->top];
    c = f.c, ip = f.ip, base = f.base, mark = f.mark;
    RELOAD();
    r[ip->a] = v;
    STEP();
}
L_EX: {
    DEPTH_NOW();
    V v = e->ex(e, c, ip->t, base);
    RELOAD();
    r[ip->a] = v;
    STEP();
}
L_ST: {
    DEPTH_NOW();
    int32_t f = e->stmt(e, c, ip->t, base);
    RELOAD();
    switch (f) {
    case 0: STEP();
    case 1: ip = c->ops + (uint32_t)ip->i; NEXT();                        // break
    case 2: ip = c->ops + ((uint32_t)ip->b | (uint32_t)ip->c << 16); NEXT(); // continue
    default: {                                                            // return, with the value in m.ret
        V v = e->ret;
        if (c->tidy) tn_release(mark);
        if (VF->top == first) return v;
        fvm_function_leave();
        frame fr = VF->frames[--VF->top];
        c = fr.c, ip = fr.ip, base = fr.base, mark = fr.mark;
        RELOAD();
        r[ip->a] = v;
        STEP();
    }
    }
}
L_MARK: r[ip->a] = (V)(uintptr_t)tn_mark(); STEP();
L_REL: tn_release((void *)(uintptr_t)r[ip->a]); STEP();
}
