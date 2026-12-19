/* Runs the Fledge port of AIVERSE bounty.lua (bounty.fdg) on the game of bounty.txt and prints what it does;
 * bounty_lua.lua does the same with the original script. tests/embed_aiverse.sh compares them.
 * Usage: bounty DIR [jit] */
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "fledge.h"

typedef struct { int32_t id, owner, r, reward, until; double x, z; bool live; } Flag;
typedef struct { int32_t id, owner; double x, z; bool alive; int32_t hired, last_hit; } Unit;
typedef struct { int32_t placed, paid, expired, seq; } Stats;

static Flag flags[32];
static Unit us[32];
static char types[32][16];
static int nu = 1;
static Stats st;
static fledge_program *p;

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
static int tick;
#define S(v) (int)(v).len, (v).s
static fledge_value h_message(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("%d message %lld: %.*s at %g %g\n", tick, (long long)a[0].i, S(a[1]), a[2].f, a[3].f); return fledge_none(); }
static fledge_value h_buff(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("%d buff %lld %.*s %g %g\n", tick, (long long)a[0].i, S(a[1]), a[2].f, a[3].f); return fledge_none(); }
static fledge_value h_give(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("%d give %lld %.*s %lld\n", tick, (long long)a[0].i, S(a[1]), (long long)a[2].i); return fledge_none(); }
static fledge_value h_log(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("%d log %.*s\n", tick, S(a[0])); return fledge_none(); }
static fledge_value h_order(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; printf("%d order %lld %.*s %g %g\n", tick, (long long)a[0].i, S(a[1]), a[2].f, a[3].f); return fledge_none(); }
static fledge_value h_type_of(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_str(types[a[0].i]); }
/* the alive units of owner within radius, by id */
static fledge_value h_units_near(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    static int32_t ids[32];
    int k = 0;
    for (int i = 1; i < nu; i++) {
        double dx = us[i].x - a[1].f, dz = us[i].z - a[2].f;
        if (us[i].alive && us[i].owner == a[0].i && dx * dx + dz * dz <= a[3].f * a[3].f) ids[k++] = i;
    }
    return fledge_array(ids, k);
}
static void call(const char *f, fledge_value *a, int n) {
    char *err = 0;
    if (fledge_call(p, f, a, n, 0, &err)) { printf("%s: %s\n", f, err); exit(1); }
}

int main(int argc, char **argv) {
    fledge_context *c = fledge_context_new();
    if (argc > 2 && fledge_context_jit(c, 1)) return 3;
    if (fledge_type(c, "struct Flag { id, owner, r, reward, until: int, x, z: f64, live: bool }") != sizeof(Flag) ||
        fledge_type(c, "struct Unit { id, owner: int, x, z: f64, alive: bool, hired, last_hit: int }") != sizeof(Unit) ||
        fledge_type(c, "struct Stats { placed, paid, expired, seq: int }") != sizeof(Stats)) { printf("sizes\n"); return 1; }
    fledge_context_host(c, "fn message(owner: int, text: str, x: f64, z: f64)", h_message, 0);
    fledge_context_host(c, "fn buff(h: int, stat: str, add: f64, mul: f64)", h_buff, 0);
    fledge_context_host(c, "fn give(owner: int, what: str, n: int)", h_give, 0);
    fledge_context_host(c, "fn log(s: str)", h_log, 0);
    fledge_context_host(c, "fn units_near(owner: int, x: f64, z: f64, radius: f64) -> [int]", h_units_near, 0);
    fledge_context_host(c, "fn type_of(h: int) -> str", h_type_of, 0);
    fledge_context_host(c, "fn order(h: int, what: str, x: f64, z: f64)", h_order, 0);
    char *err = 0;
    p = fledge_context_compile(c, slurp(argv[1], "bounty.fdg"), &err);
    if (!p) { printf("%s\n", err); return 1; }
    char *text = slurp(argv[1], "bounty.txt"), *save = 0;
    struct { char what[8]; int tick, a, b, c, d; double x, z; } ev[64];
    int nev = 0, ticks = 0;
    for (char *line = strtok_r(text, "\n", &save); line; line = strtok_r(0, "\n", &save)) {
        char w[8];
        sscanf(line, "%7s", w);
        if (!strcmp(w, "unit")) {
            Unit *x = &us[nu];
            sscanf(line, "unit %d %d %lf %lf %15s", &x->id, &x->owner, &x->x, &x->z, types[nu]);
            x->alive = true;
            nu++;
        } else if (!strcmp(w, "place")) {
            strcpy(ev[nev].what, w);
            sscanf(line, "place %d %d %lf %lf %d %d", &ev[nev].tick, &ev[nev].a, &ev[nev].x, &ev[nev].z, &ev[nev].b, &ev[nev].c);
            nev++;
        } else if (!strcmp(w, "damage")) {
            strcpy(ev[nev].what, w);
            sscanf(line, "damage %d %d %d", &ev[nev].tick, &ev[nev].a, &ev[nev].b);
            nev++;
        } else if (!strcmp(w, "die")) {
            strcpy(ev[nev].what, w);
            sscanf(line, "die %d %d", &ev[nev].tick, &ev[nev].a);
            nev++;
        } else if (!strcmp(w, "run")) sscanf(line, "run %d", &ticks);
    }
    fledge_value FL = fledge_array(flags, 32), US = fledge_array(us, nu), ST = fledge_struct(&st);
    for (tick = 0; tick <= ticks; tick++) {
        for (int k = 0; k < nev; k++) {
            if (ev[k].tick != tick) continue;
            if (!strcmp(ev[k].what, "place")) {
                fledge_value a[9] = {fledge_int(ev[k].a), fledge_float(ev[k].x), fledge_float(ev[k].z), fledge_int(ev[k].b), fledge_int(ev[k].c), fledge_int(tick), fledge_int(1), ST, FL};
                call("place_bounty", a, 9);
            } else if (!strcmp(ev[k].what, "damage")) {
                fledge_value a[3] = {fledge_int(ev[k].a), fledge_int(ev[k].b), US};
                call("on_damage", a, 3);
            } else {
                us[ev[k].a].alive = false;
                printf("%d died %d\n", tick, ev[k].a);
                fledge_value a[4] = {fledge_int(ev[k].a), ST, FL, US};
                call("on_unit_died", a, 4);
            }
        }
        fledge_value a[4] = {fledge_int(tick), ST, FL, US};
        call("every_second", a, 4);
        if (tick > 0 && tick % 60 == 0) {
            fledge_value b[2] = {ST, US};
            call("every_minute", b, 2);
        }
    }
    fledge_free(p);
    return 0;
}
