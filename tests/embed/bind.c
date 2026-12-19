/* Uses the bindings that tools/fledge_bind.py made from bind_api.h (tests/embed_script.sh). Usage: bind JIT */
#include <stdio.h>
#include <stdlib.h>
#include "fledge.h"
#include "bind_api.h"

int fledge_bind_bind_api(fledge_context *c);
static Unit units[3] = {{1, 2, 70, 1, true}, {9, 4, 20, 2, true}, {50, 50, 5, 2, true}};
static const char *names[3] = {"hero", "orc", "troll"};
int32_t unit_count(void) { return 3; }
Unit *unit_at(int32_t i) { return i >= 0 && i < 3 ? &units[i] : 0; }
float unit_dist2(const Unit *a, const Unit *b) { float dx = a->x - b->x, dz = a->z - b->z; return dx * dx + dz * dz; }
void unit_move(Unit *u, double dx, double dz) { u->x += (float)dx; u->z += (float)dz; }
const char *unit_name(int32_t i) { return names[i]; }
int fmt(const char *f, ...) { (void)f; return 0; }

static const char *SRC =
    "fn step() {\n"
    "\tfor i in 0..unit_count()-1 {\n"
    "\t\tunit_move(unit_at(i), 2.5, 0.0)\n"
    "\t}\n"
    "}\n"
    "fn names() -> str {\n"
    "\treturn unit_name(0)+\" \"+unit_name(1)\n"
    "}\n"
    "fn nearest() -> int {\n"
    "\tvar best = -1\n"
    "\tvar d = f32(1e30)\n"
    "\tfor i in 1..unit_count() {\n"
    "\t\tlet e = unit_dist2(unit_at(0), unit_at(i))\n"
    "\t\tif e < d {\n"
    "\t\t\td = e\n"
    "\t\t\tbest = i\n"
    "\t\t}\n"
    "\t}\n"
    "\treturn best\n"
    "}\n"
    "fn first_hp() -> int {\n"
    "\treturn unit_at(0).hp\n"
    "}\n";

int main(int argc, char **argv) {
    fledge_context *c = fledge_context_new();
    if (argc > 1 && atoi(argv[1]) && fledge_context_jit(c, 1)) return 3;
    printf("bound: %d\n", fledge_bind_bind_api(c));
    char *err = 0;
    fledge_program *p = fledge_context_compile(c, SRC, &err);
    if (!p) { printf("%s\n", err); return 1; }
    fledge_value r;
    if (fledge_call(p, "step", 0, 0, 0, &err)) { printf("%s\n", err); return 1; }
    printf("moved: %.1f %.1f | %.1f %.1f\n", units[0].x, units[0].z, units[1].x, units[1].z);
    fledge_call(p, "names", 0, 0, &r, &err);
    printf("names: %s\n", r.s);
    fledge_call(p, "nearest", 0, 0, &r, &err);
    printf("nearest: %lld\n", (long long)r.i);
    fledge_call(p, "first_hp", 0, 0, &r, &err);
    printf("first hp: %lld\n", (long long)r.i);
    return 0;
}
