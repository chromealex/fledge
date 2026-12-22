// The dispatch loop, included twice by vm.c: FVM_NAME is its name; with FVM_COUNTED it counts steps (calls and
// jumps back) for the limits of embedded programs, without it the code is as fast as it was before limits.
// Run code c with registers from `base` on; gives its value.
V FVM_NAME(fvm_env *e, const fvm_code *c, size_t base) {
    vm_frames *VF = e->fr;
    // opcode + 128 is a jump back (vm.rs lower): counted, it takes a step first (LB_ below), else it is the same
#define L(n) [O_##n] = &&L_##n,
#if FVM_COUNTED
#define LB(n) [128 + O_##n] = &&LB_##n,
#else
#define LB(n) [128 + O_##n] = &&L_##n,
#endif
    static void *const lab[256] = {FVM_OPS(L) FVM_OPS(LB)};
#undef L
#undef LB
    const fvm_ins *ip = c->ops;
    V *r = e->st + base;
    void *mark = c->tidy ? tn_mark() : 0;
    if (c->tidy > 1) tidy_in(c, r);
    if (e->depth <= 1) VF->top = 0; // the first call of a program or test: frames left by a runtime error are gone
    size_t first = VF->top; // frames from here on are calls inside this call of fvm_exec
    int64_t depth0 = e->depth;
    size_t limit = first + (size_t)(DEPTH - depth0); // calls may go this deep
#if FVM_COUNTED
    VF->fuel = *e->fuel; // kept in VF, and written back before Rust code runs
    void *back = 0;      // where L_REFUEL goes on
#endif
#define DEPTH_NOW() (e->depth = depth0 + (int64_t)(VF->top - first))
#define LINE() ((int64_t)c->lines[ip - c->ops])
// Every instruction has its own jump to the next one: the empty asm with a number of its own (%=) keeps the
// compiler from merging them into one shared jump, which predicts badly.
#define NEXT() do { void *to_ = lab[ip->op]; __asm__ volatile("/* %= */" : "+r"(to_)); goto *to_; } while (0)
#define STEP() do { ip++; NEXT(); } while (0)
#define RELOAD() (r = e->st + base)
#if FVM_COUNTED
// a step; when the fuel runs out, L_REFUEL asks for more and goes on at `then` (one place that calls out keeps
// the registers of the rest free)
#define TICK(then) do { if (__builtin_expect(--VF->fuel < 0, 0)) { back = &&then; goto L_REFUEL; } } while (0)
#define OUT() (*e->fuel = VF->fuel)
#define IN() (VF->fuel = *e->fuel)
#else
#define TICK(then) ((void)0)
#define OUT() ((void)0)
#define IN() ((void)0)
#endif
#define JUMP(cond) do { if (cond) { ip = c->ops + ip->t; NEXT(); } STEP(); } while (0)
    NEXT();
L_MOV: r[ip->a] = r[ip->b]; STEP();
L_MOV2: {
    // The second move may read the first move's destination.
    r[ip->a] = r[ip->b];
    r[ip->c] = r[ip->i];
    ip += 2;
    NEXT();
}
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
L_JTAGNE: JUMP(ld(KI32, P(r[ip->a])) != (V)ip->i);
L_JTAGNE64: {
    const char *p = P(r[ip->a]);
    if (ld(KI32, p) == (V)ip->i) STEP();
    r[ip->b] = ld(KU64, p + ip->c);
    ip = c->ops + ip->t;
    NEXT();
}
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
// Counted execution still visits every original branch, including its line and fuel check.
L_STSTRIDE:
#if FVM_COUNTED
    goto L_STX;
#else
{
    V arr = r[ip->a], idx = r[ip->b], value = r[ip->c], step = r[ip->i], end = r[ip->t];
    // One range check for a positive stride. The final index fits in int64_t
    // because both the array length and step fit in int32_t.
    if (!(idx >= 0 && idx < end && end <= LEN(arr) && step > 0 && step <= INT32_MAX)) goto L_STX;
    int64_t i = (int64_t)idx, stop = (int64_t)end, delta = (int64_t)step;
    int k = ip->k;
    char *data = DATA(arr);
    do {
        if (k == KU8 || k == KI8) ((uint8_t *)data)[i] = (uint8_t)value;
        else st(k, data + (size_t)i * SIZE[k], value);
        i += delta;
    } while (i < stop);
    r[ip->b] = i;
    ip += 3;
    NEXT();
}
#endif
L_FORFILTER:
#if FVM_COUNTED
    goto L_FOR;
#else
{
    const fvm_ins *load = c->ops + ip->t;
    V idx = r[ip->a], end = r[ip->b];
    // The body may have replaced the array. Only read it if another load will run.
    if (idx < 0 || idx >= end || idx + 1 >= end || end > LEN(r[load->b])) goto L_FOR;
    int64_t i = (int64_t)idx, stop = (int64_t)end;
    const char *data = DATA(r[load->b]);
    int k = load->k;
    while (++i < stop) {
        V item = k == KU8 ? (uint8_t)data[i] : ld(k, data + (size_t)i * SIZE[k]);
        r[load->a] = item;
        if (item) {
            r[ip->a] = i;
            ip = load + 2;
            NEXT();
        }
    }
    r[ip->a] = i;
    STEP();
}
#endif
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
L_HASH: r[ip->a] = tn_hash64((int64_t)r[ip->b], ip->c); STEP();
L_ROUNDF: r[ip->a] = FV((double)(float)F(r[ip->b])); STEP();
L_ITOF: r[ip->a] = FV((double)(int64_t)r[ip->b]); STEP();
L_CALL:
    TICK(L_CALL_GO); // a call is a step; L_REFUEL comes back here
    goto L_CALL_GO;
L_CALL_GO: {
    const fvm_code *callee = e->codes[ip->t];
    if (!callee) {
        DEPTH_NOW();
        OUT();
        V v = e->call(e, ip->t, base + ip->b);
        IN();
        RELOAD();
        r[ip->a] = v;
        STEP();
    }
    if (VF->top >= limit) fail(9, 0, 0, 0);
    if (VF->top == VF->cap) {
        VF->cap = VF->cap ? VF->cap * 2 : 32;
        VF->frames = realloc(VF->frames, VF->cap * sizeof(frame));
    }
    VF->frames[VF->top++] = (frame){c, ip, base, mark};
    base += ip->b;
    if (base + callee->frame > e->len) e->grow(e, base + callee->frame);
    RELOAD();
    c = callee;
    mark = c->tidy ? tn_mark() : 0;
    if (c->tidy > 1) tidy_in(c, r);
    ip = c->ops;
    NEXT();
}
L_RET0:
L_RET: {
    V v = ip->op == O_RET ? r[ip->a] : 0;
    TIDY_END();
    if (VF->top == first) { OUT(); return v; }
    frame f = VF->frames[--VF->top];
    c = f.c, ip = f.ip, base = f.base, mark = f.mark;
    RELOAD();
    r[ip->a] = v;
    STEP();
}
L_EX: {
    DEPTH_NOW();
    OUT();
    V v = e->ex(e, c, ip->t, base);
    IN();
    RELOAD();
    r[ip->a] = v;
    STEP();
}
L_ST: {
    DEPTH_NOW();
    OUT();
    int32_t f = e->stmt(e, c, ip->t, base);
    IN();
    RELOAD();
    switch (f) {
    case 0: STEP();
    case 1: ip = c->ops + (uint32_t)ip->i; NEXT();                        // break
    case 2:                                                               // continue
        if (c->ops + ((uint32_t)ip->b | (uint32_t)ip->c << 16) <= ip) TICK(L_CONT_GO); // back: a step
        goto L_CONT_GO;
    default: {                                                            // return, with the value in m.ret
        V v = e->ret;
        TIDY_END();
        if (VF->top == first) { OUT(); return v; }
        frame fr = VF->frames[--VF->top];
        c = fr.c, ip = fr.ip, base = fr.base, mark = fr.mark;
        RELOAD();
        r[ip->a] = v;
        STEP();
    }
    }
}
L_CONT_GO:
    ip = c->ops + ((uint32_t)ip->b | (uint32_t)ip->c << 16);
    NEXT();
L_MARK:
    r[ip->a] = (V)(uintptr_t)tn_mark();
    if (ip->b) r[ip->a] |= (V)tn_del_in() << 64;
    STEP();
L_LIVE:
    if (__builtin_expect(*(uint32_t *)(P(r[ip->a]) + ip->i) != 0, 0)) fail(35, LINE(), 0, 0);
    STEP();
L_REL:
    tn_release((void *)(uintptr_t)r[ip->a]);
    if (ip->b) rel_more(ip->b, r[ip->a]);
    STEP();
#if FVM_COUNTED
#define LB(n) LB_##n: TICK(L_##n); goto L_##n;
    FVM_OPS(LB)
#undef LB
L_REFUEL:
    *e->fuel = VF->fuel;
    DEPTH_NOW();
    e->refuel(e, LINE());
    VF->fuel = *e->fuel;
    goto *back;
#endif
}
#undef DEPTH_NOW
#undef LINE
#undef NEXT
#undef STEP
#undef RELOAD
#undef TICK
#undef OUT
#undef IN
#undef JUMP
#undef ITEM
#undef FLD
#undef ICMP
