/* Embedding for game scripts (spec/embedding.md): host structs and arrays seen in place, results, host functions
 * that call back into Fledge, handles with destructors, C functions of the host, coroutines that wait for frames
 * and events. tests/embed_script.sh builds it and runs it in the interpreter and as machine code.
 * Usage: script DIR JIT (DIR has script.fdg; JIT 1 for machine code). */
#include <pthread.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include "fledge.h"

typedef struct { float x, z; int32_t hp; uint8_t team; bool alive; } Unit;

static Unit units[4] = {{0, 0, 100, 1, true}, {3, 4, 40, 1, true}, {10, 0, 70, 2, true}, {1, 1, 5, 2, false}};
static fledge_program *prog;

static char *slurp(const char *dir, const char *name) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { printf("cannot read %s\n", path); exit(1); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *s = malloc((size_t)n + 1);
    if (fread(s, 1, (size_t)n, f) != (size_t)n) exit(1);
    s[n] = 0;
    fclose(f);
    return s;
}

static int frame;
static fledge_value h_log(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("  [%d] %.*s\n", frame, (int)a[0].len, a[0].s); return fledge_none(); }
static fledge_value h_unit(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    if (a[0].i < 0 || a[0].i >= 4) return fledge_error("no such unit");
    return fledge_struct(&units[a[0].i]);
}
/* calls the script's function a[0] for 0..a[1]-1 and adds up what it gives */
static fledge_value h_each(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    char name[64];
    snprintf(name, sizeof name, "%.*s", (int)a[0].len, a[0].s);
    int64_t s = 0;
    for (int64_t i = 0; i < a[1].i; i++) {
        fledge_value arg = fledge_int(i), r;
        char *err = 0;
        int code = fledge_call(prog, name, &arg, 1, &r, &err);
        if (code) {
            static char msg[512];
            snprintf(msg, sizeof msg, "inner call failed: %s", strstr(err, "FDG") ? strstr(err, "FDG") : err);
            msg[strcspn(msg, "\"")] = 0;
            fledge_free_error(err);
            return fledge_error(msg);
        }
        s += r.i;
    }
    return fledge_int(s);
}
static int textures_alive;
typedef struct { char name[16]; int size; } Texture;
static void texture_end(void *p) { Texture *t = p; printf("  texture %s freed\n", t->name); textures_alive--; free(t); }
static Texture *texture(const fledge_value *a) {
    Texture *t = calloc(1, sizeof *t);
    snprintf(t->name, sizeof t->name, "%.*s", (int)a[0].len, a[0].s);
    t->size = (int)a[0].len * 100;
    textures_alive++;
    return t;
}
static fledge_value h_load_texture(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_handle_temp("Texture", texture(a)); }
static fledge_value h_open_texture(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_handle("Texture", texture(a)); }
static fledge_value h_texture_size(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    Texture *t = fledge_handle_get(a[0], "Texture");
    if (!t) return fledge_error("not a texture");
    return fledge_int(t->size);
}
static fledge_value h_wait(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; fledge_yield(a[0]); return fledge_none(); }
static fledge_value h_wait_event(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    fledge_value got = fledge_yield(a[0]);
    return got;
}
static float c_dist2(const Unit *a, const Unit *b) { float dx = a->x - b->x, dz = a->z - b->z; return dx * dx + dz * dz; }
static int64_t c_add(int64_t a, int64_t b) { return a + b; }

static const char *code_of(int r, const char *err) {
    static char c[8];
    if (r == 0) return "ok";
    const char *p = err ? strstr(err, "\"code\":\"") : 0;
    if (!p) return "?";
    memcpy(c, p + 8, 7);
    c[7] = 0;
    return c;
}
/* interrupts the call that runs, again and again until it has ended (one before the call starts does nothing) */
static volatile int stopped;
static void *stopper(void *x) {
    (void)x;
    struct timespec d = {0, 5 * 1000 * 1000};
    while (!stopped) { nanosleep(&d, 0); fledge_interrupt(prog); }
    return 0;
}
static fledge_value call(const char *f, const fledge_value *args, int n, const char *label) {
    fledge_value v = fledge_none();
    char *err = 0;
    int r = fledge_call(prog, f, args, n, &v, &err);
    if (r) {
        const char *m = err ? strstr(err, "\"message\":\"") : 0;
        printf("%s: %s %.*s\n", label, code_of(r, err), m ? (int)strcspn(m + 11, "\"") : 0, m ? m + 11 : "");
    }
    fledge_free_error(err);
    return v;
}

struct step { fledge_co *co; long long got; };
static void *one_step(void *p) {
    struct step *s = p;
    fledge_value o;
    char *err = 0;
    if (fledge_co_resume(s->co, fledge_none(), &o, &err) == 0) s->got = o.i;
    return 0;
}

/* one of the threads of the host that call at the same time: calls in calls, and a coroutine in between */
static void *caller(void *p) {
    struct step *s = p;
    char *err = 0;
    for (int i = 0; i < 40; i++) {
        fledge_value a[2] = { fledge_int(i % 9 + 1), fledge_int(7) }, r;
        fledge_co *co = i % 4 ? 0 : fledge_co_new(prog, "deep", a, 2, &err);
        struct step in = { co, 0 };
        if (co) one_step(&in);
        if (fledge_call(prog, "down", a, 1, &r, &err)) { printf("down: %s\n", err); return 0; }
        s->got += r.i;
        if (co) { one_step(&in); one_step(&in); s->got += in.got; fledge_co_free(co); }
    }
    return 0;
}

int main(int argc, char **argv) {
    alarm(60); /* a limit that does not stop a call must fail the test, not hang it */
    if (argc < 3) return 2;
    fledge_context *c = fledge_context_new();
    if (fledge_context_jit(c, atoi(argv[2]))) { printf("no machine code here\n"); return 1; }
    int64_t size = fledge_type(c, "struct Unit { x: f32, z: f32, hp: int, team: u8, alive: bool }");
    printf("Unit: %lld bytes, C: %zu\n", (long long)size, sizeof(Unit));
    printf("bad type: %lld\n", (long long)fledge_type(c, "struct Bad { s: str }"));
    fledge_handle_type(c, "Texture", texture_end);
    fledge_context_host(c, "fn log(s: str)", h_log, 0);
    fledge_context_host(c, "fn unit(id: int) -> Unit", h_unit, 0);
    fledge_context_host(c, "fn each(name: str, n: int) -> long", h_each, 0);
    fledge_context_host(c, "fn load_texture(name: str) -> Texture", h_load_texture, 0);
    fledge_context_host(c, "fn open_texture(name: str) -> Texture", h_open_texture, 0);
    fledge_context_host(c, "fn texture_size(t: Texture) -> int", h_texture_size, 0);
    fledge_context_host(c, "fn wait(frames: int)", h_wait, 0);
    fledge_context_host(c, "fn wait_event(name: str) -> str", h_wait_event, 0);
    fledge_extern(c, "fn dist2(a: Unit, b: Unit) -> f32", (const void *)c_dist2);
    fledge_extern(c, "fn add(a: long, b: long) -> long", (const void *)c_add);
    char *err = 0;
    prog = fledge_context_compile(c, slurp(argv[1], "script.fdg"), &err);
    if (!prog) { printf("compile: %s\n", err); return 1; }
    printf("machine code: %d\n", fledge_is_jit(prog));

    fledge_value a[3];
    a[0] = fledge_array(units, 4); a[1] = fledge_float(2.0);
    call("move_all", a, 2, "move_all");
    printf("moved: %.1f %.1f | %.1f %.1f | %.1f %.1f (dead stays)\n", units[0].x, units[0].z, units[1].x, units[1].z, units[3].x, units[3].z);
    printf("total_hp: %lld\n", (long long)call("total_hp", a, 1, "total_hp").i);
    a[0] = fledge_int(1); a[1] = fledge_int(15);
    long long hurt1 = (long long)call("hurt", a, 2, "hurt").i; // before the rest: C may evaluate arguments in any order
    printf("hurt: %lld, host sees %d\n", hurt1, units[1].hp);
    a[1] = fledge_int(30);
    long long hurt2 = (long long)call("hurt", a, 2, "hurt").i; // before the rest: C may evaluate arguments in any order
    printf("hurt: %lld, alive %d\n", hurt2, units[1].alive);
    a[0] = fledge_int(9);
    call("hurt", a, 2, "hurt 9");
    Unit *ptrs[2] = {&units[2], &units[0]};
    a[0] = fledge_array_ptrs((void *const *)ptrs, 2);
    printf("total_hp by pointers: %lld\n", (long long)call("total_hp", a, 1, "total_hp").i);

    double xs[5] = {1, 2, 3, 4, 5.5};
    a[0] = fledge_array(xs, 5);
    printf("sum: %.1f\n", call("sum", a, 1, "sum").f);
    int32_t is[4] = {1, 2, 3, 4};
    a[0] = fledge_array(is, 4);
    call("double_all", a, 1, "double_all");
    printf("doubled: %d %d %d %d\n", is[0], is[1], is[2], is[3]);
    long long grown = (long long)call("grow", a, 1, "grow").i; // before the rest: C may evaluate arguments in any order
    printf("grow: %lld, host keeps %d %d %d %d\n", grown, is[0], is[1], is[2], is[3]);
    a[0] = fledge_int(5);
    fledge_value sq = call("squares", a, 1, "squares");
    int32_t *sqi = (int32_t *)sq.s;
    printf("squares: %lld items, last %d\n", (long long)sq.len, sqi[4]);
    a[0] = fledge_float(1.25);
    fledge_value mu = call("make_unit", a, 1, "make_unit");
    Unit *m = (Unit *)mu.s;
    printf("make_unit: %.2f %.2f %d %d %d\n", m->x, m->z, m->hp, m->team, m->alive);
    a[0] = fledge_array(units, 4);
    fledge_value st = call("strongest", a, 1, "strongest");
    printf("strongest: %lld:", (long long)st.len);
    for (int i = 0; i < st.len; i++) printf(" %d", ((Unit *)st.s)[i].hp);
    printf("\n");
    a[0] = fledge_int(3);
    fledge_value tg = call("tags", a, 1, "tags");
    printf("tags: %lld %s %s\n", (long long)tg.len, ((const char **)tg.s)[0], ((const char **)tg.s)[2]);
    const char *words[3] = {"ox", "zebra", "cat"};
    a[0] = fledge_array_ptrs((void *const *)words, 3);
    printf("longest: %s\n", call("longest", a, 1, "longest").s);
    a[0] = fledge_array(units, 4); a[1] = fledge_int(0);
    printf("nearest to 0: %lld\n", (long long)call("nearest", a, 2, "nearest").i);
    a[0] = fledge_int(40); a[1] = fledge_int(2);
    printf("adder: %lld\n", (long long)call("adder", a, 2, "adder").i);

    a[0] = fledge_int(10);
    printf("callback_sum: %lld\n", (long long)call("callback_sum", a, 1, "callback_sum").i);
    call("callback_fails", a, 0, "callback_fails");
    a[0] = fledge_int(20);
    printf("deeper: %lld\n", (long long)call("deeper", a, 1, "deeper").i);
    a[0] = fledge_int(3);
    printf("after callbacks: %lld\n", (long long)call("callback_sum", a, 1, "callback_sum").i);

    printf("textures: %lld\n", (long long)call("textures", a, 0, "textures").i);
    printf("textures alive after the call: %d\n", textures_alive);
    a[0] = fledge_str("sky");
    fledge_value t = call("keep_texture", a, 1, "keep_texture");
    printf("kept: kind %d, alive %d\n", t.kind, textures_alive);
    printf("use_texture: %lld\n", (long long)call("use_texture", &t, 1, "use_texture").i);
    fledge_handle_free(t);
    printf("freed: alive %d, get %s\n", textures_alive, fledge_handle_get(t, "Texture") ? "a pointer" : "null"); /* not %p: glibc prints (nil) */
    call("use_texture", &t, 1, "use_texture freed");
    call("forged", a, 0, "forged");

    /* coroutines: two patrols wait for frames, then for an event */
    fledge_co *co[2];
    int wake[2] = {0, 0};
    char waits[2][32] = {"", ""};
    for (int i = 0; i < 2; i++) {
        a[0] = fledge_int(i); a[1] = fledge_int(3 - i);
        co[i] = fledge_co_new(prog, "patrol", a, 2, &err);
    }
    double x0 = units[0].x;
    for (frame = 0; frame < 12; frame++) {
        const char *event = frame == 8 ? "door" : 0;
        for (int i = 0; i < 2; i++) {
            if (fledge_co_status(co[i]) == 3) continue;
            fledge_value in = fledge_none();
            if (waits[i][0]) {
                if (!event || strcmp(event, waits[i])) continue;
                in = fledge_str("door:open");
                waits[i][0] = 0;
            } else if (frame < wake[i]) continue;
            fledge_value out;
            int r = fledge_co_resume(co[i], in, &out, &err);
            if (r == 2 && out.kind == FLEDGE_INT) wake[i] = frame + (int)out.i;
            else if (r == 2 && out.kind == FLEDGE_STR) snprintf(waits[i], sizeof waits[i], "%.*s", (int)out.len, out.s);
            else if (r == 0) printf("  [%d] patrol %d ended: %lld\n", frame, i, (long long)out.i);
            else printf("  [%d] patrol %d: %d %s\n", frame, i, r, err);
        }
    }
    printf("unit 0 moved by %.1f\n", units[0].x - x0);
    for (int i = 0; i < 2; i++) fledge_co_free(co[i]);
    fledge_value o;
    fledge_co *s = fledge_co_new(prog, "stuck", 0, 0, &err);
    printf("stuck: %d", fledge_co_resume(s, fledge_none(), &o, &err));
    printf(" status %d\n", fledge_co_status(s));
    fledge_co_free(s);
    printf("stuck freed\n");
    s = fledge_co_new(prog, "crash_later", 0, 0, &err);
    int r1 = fledge_co_resume(s, fledge_none(), &o, &err);
    int r2 = fledge_co_resume(s, fledge_none(), &o, &err);
    printf("crash_later: %d %d %s\n", r1, r2, code_of(r2, err));
    fledge_free_error(err);
    err = 0;
    printf("again: %d\n", fledge_co_resume(s, fledge_none(), &o, &err));
    fledge_free_error(err);
    fledge_co_free(s);
    printf("yield outside: %d\n", fledge_yield(fledge_int(1)).kind);
    /* many coroutines at once */
    enum { N = 1000 };
    static fledge_co *many[N];
    long long ends = 0;
    for (int i = 0; i < N; i++) { a[0] = fledge_int(i); many[i] = fledge_co_new(prog, "ping", a, 1, &err); }
    for (int round = 0; round < 2; round++)
        for (int i = 0; i < N; i++) {
            int r = fledge_co_resume(many[i], fledge_str("go"), &o, &err);
            if (r == 0) ends += o.i;
        }
    printf("many: %lld\n", ends);
    for (int i = 0; i < N; i++) fledge_co_free(many[i]);

    /* loops with large data that wait in the middle, mixed with each other and with calls; two end early */
    ends = 0;
    for (int i = 0; i < 8; i++) { a[0] = fledge_int(i); many[i] = fledge_co_new(prog, "rounds", a, 1, &err); }
    for (int round = 0; round < 4; round++) {
        for (int i = 7; i >= 0; i--) {
            if (!many[i]) continue;
            if (round == 2 && i % 4 == 1) { fledge_co_free(many[i]); many[i] = 0; continue; }
            if (fledge_co_resume(many[i], fledge_none(), &o, &err) == 0) ends += o.i;
            if (i == 3) { a[0] = fledge_int(2000); call("hog", a, 1, "hog"); }
        }
    }
    printf("rounds: %lld\n", ends);
    for (int i = 0; i < 8; i++) if (many[i]) fledge_co_free(many[i]);

    /* the same with long texts, every other step on a thread of its own */
    ends = 0;
    for (int i = 0; i < 8; i++) { a[0] = fledge_int(100 * i); many[i] = fledge_co_new(prog, "texts", a, 1, &err); }
    for (int round = 0; round < 4; round++)
        for (int i = 0; i < 8; i++) {
            struct step st = { many[i], 0 };
            if ((round + i) % 2) { pthread_t t; pthread_create(&t, 0, one_step, &st); pthread_join(t, 0); }
            else one_step(&st);
            ends += st.got;
        }
    printf("texts: %lld\n", ends);
    for (int i = 0; i < 8; i++) fledge_co_free(many[i]);

    /* calls inside of calls that wait, each at a depth of its own, begun in one order and ended in another, every other
       one on a thread; and a call from the host while calls of the script are open */
    ends = 0;
    for (int i = 0; i < 8; i++) { a[0] = fledge_int(i + 1); a[1] = fledge_int(100 * i); many[i] = fledge_co_new(prog, "deep", a, 2, &err); }
    for (int round = 0; round < 3; round++)
        for (int k = 0; k < 8; k++) {
            int i = (k * (2 * round + 1) + round) % 8;
            struct step st = { many[i], 0 };
            if ((round + k) % 2) { pthread_t t; pthread_create(&t, 0, one_step, &st); pthread_join(t, 0); }
            else one_step(&st);
            ends += st.got;
        }
    for (int i = 0; i < 8; i++) fledge_co_free(many[i]);
    a[0] = fledge_int(4);
    printf("calls in calls: %lld %lld\n", ends, (long long)call("down", a, 1, "down").i);

    pthread_t callers[6];
    struct step sums[6] = {0};
    for (int i = 0; i < 6; i++) pthread_create(&callers[i], 0, caller, &sums[i]);
    ends = 0;
    for (int i = 0; i < 6; i++) { pthread_join(callers[i], 0); ends += sums[i].got; }
    printf("six threads: %lld\n", ends);

    /* sorts that wait in the middle, until all have ended; every other step on a thread */
    ends = 0;
    for (int i = 0; i < 8; i++) { a[0] = fledge_int(20 + i); many[i] = fledge_co_new(prog, i % 2 ? "sorts_up" : "sorts_down", a, 1, &err); }
    for (int n = 0, left = 8; left; n++)
        for (int i = 0; i < 8; i++) {
            if (!many[i]) continue;
            struct step st = { many[i], 0 };
            if ((n + i) % 2) { pthread_t t; pthread_create(&t, 0, one_step, &st); pthread_join(t, 0); }
            else one_step(&st);
            if (fledge_co_status(many[i]) == 3) { ends += st.got; fledge_co_free(many[i]); many[i] = 0; left--; }
        }
    printf("sorts: %lld\n", ends);

    /* the first of two that run side by side ends, then the other one has a runtime error */
    many[0] = fledge_co_new(prog, "crash_later", 0, 0, &err);
    many[1] = fledge_co_new(prog, "crash_later", 0, 0, &err);
    for (int i = 0; i < 4; i++) {
        int r = fledge_co_resume(many[i % 2], fledge_none(), &o, &err);
        if (r != 2) printf("crash %d: %d %s\n", i % 2, r, strstr(err, "FDG1001") ? "FDG1001" : err);
    }
    fledge_co_free(many[0]);
    fledge_co_free(many[1]);

    /* limits, also in machine code: time, interrupt from another thread, memory */
    fledge_set_time(prog, 20000);
    call("spin", a, 0, "time");
    fledge_set_time(prog, 0);
    fledge_set_interruptible(prog, 1); /* the interpreter counts steps only then; machine code needs nothing */
    pthread_t th;
    pthread_create(&th, 0, stopper, 0);
    call("spin", a, 0, "interrupt");
    stopped = 1;
    pthread_join(th, 0);
    fledge_set_interruptible(prog, 0);
    fledge_set_memory(prog, 1 << 20);
    a[0] = fledge_int(1 << 22);
    call("hog", a, 1, "memory");
    fledge_set_memory(prog, 0);
    a[0] = fledge_int(100);
    printf("after limits: %lld\n", (long long)call("hog", a, 1, "hog").i);
    fledge_free(prog);
    return 0;
}
