// C++ host of tests/export/cstruct.fdg: its own structs, declared before Fledge existed, cast to the ones of the
// header, which @c lays out the same way.
#include "cstruct.h"
#include <cstddef>
#include <cstdio>
#include <vector>

struct MyParticle {
    bool alive;
    double x;
    int32_t id;
    float w;
    uint8_t kind;
};
struct MyPair {
    uint8_t a;
    MyParticle p;
    uint16_t b;
};
static_assert(sizeof(MyParticle) == sizeof(Particle), "size");
static_assert(offsetof(MyParticle, x) == offsetof(Particle, x) && offsetof(MyParticle, id) == offsetof(Particle, id) &&
                  offsetof(MyParticle, w) == offsetof(Particle, w) && offsetof(MyParticle, kind) == offsetof(Particle, kind),
              "offsets");
static_assert(sizeof(MyPair) == sizeof(Pair) && offsetof(MyPair, p) == offsetof(Pair, p) && offsetof(MyPair, b) == offsetof(Pair, b), "pair");

struct MySpin {
    bool on;
    float axis[3];
    double rate;
};
struct MyBody {
    uint8_t layer;
    float pos[3];
    double mass;
    uint16_t kind;
    MySpin spin;
    uint32_t owner;
    int64_t home;
    bool awake;
};
static_assert(sizeof(MySpin) == sizeof(Spin) && offsetof(MySpin, axis) == offsetof(Spin, axis) && offsetof(MySpin, rate) == offsetof(Spin, rate), "spin");
static_assert(sizeof(MyBody) == sizeof(Body) && offsetof(MyBody, pos) == offsetof(Body, pos) && offsetof(MyBody, kind) == offsetof(Body, kind) &&
                  offsetof(MyBody, spin) == offsetof(Body, spin) && offsetof(MyBody, owner) == offsetof(Body, owner) &&
                  offsetof(MyBody, home) == offsetof(Body, home) && offsetof(MyBody, awake) == offsetof(Body, awake),
              "body");

static_assert(sizeof(Frame2) == 12 && alignof(Frame2) == 4 && offsetof(Frame2, frame) == 8, "frame layout");

int main() {
    if (cstruct_abi_version() != FLEDGE_CSTRUCT_ABI_VERSION) return 1;
    Frame2 frame = { { 1.5f, -2.0f }, 41 };
    Frame2 next = advance_frame(frame);
    if (frame.frame != 41 || next.frame != 42 || next.pos.x != 1.5f || next.pos.y != -2.0f) return 1;
    std::vector<MyParticle> ps = { { true, 1.0, 1, 0.5f, 1 }, { false, 2.0, 2, 1.5f, 2 } };
    double t = push_all(fl_arr_Particle{ reinterpret_cast<Particle *>(ps.data()), (int64_t)ps.size() }, 0.5);
    std::printf("push_all: %g | %d %g %d %g %d\n", t, ps[0].alive, ps[0].x, ps[0].id, ps[0].w, ps[0].kind);
    Particle m = make(9);
    std::printf("make: %d %g %d %g %d\n", m.alive, m.x, m.id, m.w, m.kind);
    MyPair q = { 1, { true, 0, 5, 0, 7 }, 300 };
    Pair qq;
    static_assert(sizeof qq == sizeof q, "copy");
    __builtin_memcpy(&qq, &q, sizeof q);
    std::printf("pair_sum: %lld\n", (long long)pair_sum(qq));
    std::vector<MyBody> bs(3);
    for (int i = 0; i < 3; i++) bs[i] = { 1, { 0, 1.0f * i, 0 }, 2, 10, { true, { 0, 2, 0 }, 8 }, 7, 4 + i, true };
    advance(fl_arr_Body{ reinterpret_cast<Body *>(bs.data()), (int64_t)bs.size() }, 0.5f);
    for (const MyBody &b : bs) std::printf("advance: %g %g %d %d %u %d\n", b.pos[1], b.spin.rate, b.spin.on, b.kind, b.owner, b.awake);
    return 0;
}
