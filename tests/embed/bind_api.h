/* A game API as a C header, for tools/fledge_bind.py (tests/embed_script.sh). */
#include <stdbool.h>
#include <stdint.h>
typedef struct { float x, z; int32_t hp; uint8_t team; bool alive; } Unit;
typedef struct { float m[16]; } Matrix;
int32_t unit_count(void);
Unit *unit_at(int32_t i);
float unit_dist2(const Unit *a, const Unit *b);
void unit_move(Unit *u, double dx, double dz);
const char *unit_name(int32_t i);
int fmt(const char *f, ...);
