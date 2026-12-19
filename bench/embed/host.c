/* The host of bench/embed: runs one workload of game.fdg (libfledge, interpreter or machine code) or game.lua
 * (Lua 5.5 or LuaJIT, through the Lua C API) and prints a line of JSON: milliseconds, a check value that must
 * be the same for every engine, and the peak memory of the process.
 * Build: cc -O2 -DENGINE_FLEDGE host.c libfledge.a -lm   or   cc -O2 -DENGINE_LUA -I<lua include> host.c -llua
 * Usage: host DIR WORKLOAD [jit]  (DIR has game.fdg and game.lua) */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>

typedef struct { float x, z, tx, tz; int32_t hp; bool alive; } Unit;
enum { UNITS = 10000, TICKS = 100, CALLS = 5000000, FROM_HOST = 1000000, EVENTS = 1000000, FIELD_TICKS = 200, W = 64 };
static Unit units[UNITS];
static int64_t logged;

static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
static long peak_kb(void) {
    struct rusage r; getrusage(RUSAGE_SELF, &r);
#ifdef __APPLE__
    return r.ru_maxrss / 1024;
#else
    return r.ru_maxrss;
#endif
}
static char *slurp(const char *dir, const char *name) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { fprintf(stderr, "cannot read %s\n", path); exit(1); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *s = malloc((size_t)n + 1);
    if (fread(s, 1, (size_t)n, f) != (size_t)n) exit(1);
    s[n] = 0;
    fclose(f);
    return s;
}
static void setup(void) {
    for (int i = 0; i < UNITS; i++) {
        units[i] = (Unit){(float)(i % 100), (float)(i / 100), (float)((i * 37) % 100), (float)((i * 53) % 100), 1 + i % 97, true};
    }
}
static int32_t c_hp(int32_t id) { return units[id].hp; }
static double pos_x(int32_t id) { return units[id].x; }
static double pos_z(int32_t id) { return units[id].z; }
static double target_x(int32_t id) { return units[id].tx; }
static double target_z(int32_t id) { return units[id].tz; }
static void set_pos(int32_t id, double x, double z) { units[id].x = (float)x; units[id].z = (float)z; }
static int64_t positions(void) { double s = 0; for (int i = 0; i < UNITS; i++) s += units[i].x + units[i].z; return (int64_t)(s * 100); }
static const char *KINDS[4] = {"damage", "tick", "unit_died", "spawn"};

#ifdef ENGINE_FLEDGE
#include "fledge.h"
static fledge_program *p;
static fledge_value h_hp(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_int(units[a[0].i].hp); }
static fledge_value h_log_len(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; logged += a[0].len; return fledge_int(a[0].len); }
static fledge_value call(const char *f, const fledge_value *a, int n) {
    fledge_value r = {0};
    char *err = 0;
    if (fledge_call(p, f, a, n, &r, &err)) { fprintf(stderr, "%s: %s\n", f, err); exit(1); }
    return r;
}
static void load(const char *dir, int jit) {
    fledge_context *c = fledge_context_new();
    if (jit && fledge_context_jit(c, 1)) exit(3);
    if (fledge_type(c, "struct Unit { x: f32, z: f32, tx: f32, tz: f32, hp: int, alive: bool }") != sizeof(Unit)) exit(4);
    fledge_context_host(c, "fn hp(id: int) -> int", h_hp, 0);
    fledge_context_host(c, "fn log_len(s: str) -> int", h_log_len, 0);
    fledge_extern(c, "fn c_hp(id: int) -> int", (const void *)c_hp);
    fledge_extern(c, "fn pos_x(id: int) -> f64", (const void *)pos_x);
    fledge_extern(c, "fn pos_z(id: int) -> f64", (const void *)pos_z);
    fledge_extern(c, "fn target_x(id: int) -> f64", (const void *)target_x);
    fledge_extern(c, "fn target_z(id: int) -> f64", (const void *)target_z);
    fledge_extern(c, "fn set_pos(id: int, x: f64, z: f64)", (const void *)set_pos);
    char *err = 0;
    p = fledge_context_compile(c, slurp(dir, "game.fdg"), &err);
    if (!p) { fprintf(stderr, "%s\n", err); exit(1); }
}
static int64_t run(const char *w) {
    fledge_value a[3];
    if (!strcmp(w, "calls") || !strcmp(w, "c_calls")) { a[0] = fledge_int(CALLS); return call(w, a, 1).i; }
    if (!strcmp(w, "from_host")) {
        int64_t s = 0;
        for (int i = 0; i < FROM_HOST; i++) { a[0] = fledge_int(i & 1023); s += call("add1", a, 1).i; }
        return s;
    }
    if (!strcmp(w, "update")) {
        a[0] = fledge_int(UNITS); a[1] = fledge_float(0.016);
        for (int t = 0; t < TICKS; t++) call("update", a, 2);
        return positions();
    }
    if (!strcmp(w, "update_view")) {
        a[0] = fledge_array(units, UNITS); a[1] = fledge_float(0.016);
        for (int t = 0; t < TICKS; t++) call("update_view", a, 2);
        return positions();
    }
    if (!strcmp(w, "events")) {
        int64_t s = 0;
        for (int i = 0; i < EVENTS; i++) { a[0] = fledge_str(KINDS[i & 3]); a[1] = fledge_int(i % UNITS); a[2] = fledge_int(i % 50); s += call("on_event", a, 3).i; }
        return s + logged;
    }
    if (!strcmp(w, "field")) {
        static int32_t f[W * W], g[W * W];
        for (int i = 0; i < W * W; i++) f[i] = ((i + 1) * 7919) % 1000;
        for (int t = 0; t < FIELD_TICKS; t++) {
            a[0] = fledge_array(t % 2 ? g : f, W * W); a[1] = fledge_array(t % 2 ? f : g, W * W);
            call("diffuse", a, 2);
        }
        int64_t s = 0;
        for (int i = 0; i < W * W; i++) s += (FIELD_TICKS % 2 ? g : f)[i];
        return s;
    }
    return -1;
}
#else
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
static lua_State *L;
static int l_hp(lua_State *s) { lua_pushinteger(s, units[lua_tointeger(s, 1)].hp); return 1; }
static int l_pos_x(lua_State *s) { lua_pushnumber(s, units[lua_tointeger(s, 1)].x); return 1; }
static int l_pos_z(lua_State *s) { lua_pushnumber(s, units[lua_tointeger(s, 1)].z); return 1; }
static int l_target_x(lua_State *s) { lua_pushnumber(s, units[lua_tointeger(s, 1)].tx); return 1; }
static int l_target_z(lua_State *s) { lua_pushnumber(s, units[lua_tointeger(s, 1)].tz); return 1; }
static int l_set_pos(lua_State *s) { set_pos((int32_t)lua_tointeger(s, 1), lua_tonumber(s, 2), lua_tonumber(s, 3)); return 0; }
static int l_log_len(lua_State *s) { size_t n; lua_tolstring(s, 1, &n); logged += (int64_t)n; lua_pushinteger(s, (lua_Integer)n); return 1; }
static void pcall(int nargs, int nres) { if (lua_pcall(L, nargs, nres, 0)) { fprintf(stderr, "%s\n", lua_tostring(L, -1)); exit(1); } }
static void load(const char *dir, int jit) {
    (void)jit;
    L = luaL_newstate();
    luaL_openlibs(L);
    lua_register(L, "hp", l_hp);
    lua_register(L, "c_hp", l_hp);
    lua_register(L, "pos_x", l_pos_x);
    lua_register(L, "pos_z", l_pos_z);
    lua_register(L, "target_x", l_target_x);
    lua_register(L, "target_z", l_target_z);
    lua_register(L, "set_pos", l_set_pos);
    lua_register(L, "log_len", l_log_len);
    char *src = slurp(dir, "game.lua");
    if (luaL_loadstring(L, src)) { fprintf(stderr, "%s\n", lua_tostring(L, -1)); exit(1); }
    pcall(0, 0);
}
static int64_t num(void) { int64_t v = (int64_t)lua_tonumber(L, -1); lua_pop(L, 1); return v; }
static int64_t run(const char *w) {
    if (!strcmp(w, "calls") || !strcmp(w, "c_calls")) { lua_getglobal(L, w); lua_pushinteger(L, CALLS); pcall(1, 1); return num(); }
    if (!strcmp(w, "from_host")) {
        int64_t s = 0;
        for (int i = 0; i < FROM_HOST; i++) { lua_getglobal(L, "add1"); lua_pushinteger(L, i & 1023); pcall(1, 1); s += num(); }
        return s;
    }
    if (!strcmp(w, "update")) {
        for (int t = 0; t < TICKS; t++) { lua_getglobal(L, "update"); lua_pushinteger(L, UNITS); lua_pushnumber(L, 0.016); pcall(2, 0); }
        return positions();
    }
    if (!strcmp(w, "events")) {
        int64_t s = 0;
        for (int i = 0; i < EVENTS; i++) {
            lua_getglobal(L, "on_event"); lua_pushstring(L, KINDS[i & 3]); lua_pushinteger(L, i % UNITS); lua_pushinteger(L, i % 50);
            pcall(3, 1); s += num();
        }
        return s + logged;
    }
    if (!strcmp(w, "field")) {
        lua_getglobal(L, "field_init"); pcall(0, 0);
        for (int t = 0; t < FIELD_TICKS; t++) { lua_getglobal(L, "field_tick"); pcall(0, 0); }
        lua_getglobal(L, "field_sum"); pcall(0, 1);
        return num();
    }
    return -1;
}
#endif

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    setup();
    double t0 = now();
    load(argv[1], argc > 3 && !strcmp(argv[3], "jit"));
    double t1 = now();
    int64_t check = !strcmp(argv[2], "load") ? 0 : run(argv[2]);
    double t2 = now();
    printf("{\"workload\":\"%s\",\"ms\":%.3f,\"load_ms\":%.3f,\"check\":%lld,\"peak_kb\":%ld}\n", argv[2], t2 - t1, t1 - t0, (long long)check, peak_kb());
    return check == -1;
}
