// n-body of bench/nbody in float. Argument: steps (default 5000000).
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
struct Body { float x, y, z, vx, vy, vz, m; };
using Bodies = std::array<Body, 5>;
static void advance(Bodies &b, float dt) {
    for (size_t i = 0; i < b.size(); i++) {
        Body &a = b[i];
        for (size_t j = i + 1; j < b.size(); j++) {
            Body &c = b[j];
            float dx = a.x - c.x, dy = a.y - c.y, dz = a.z - c.z;
            float d2 = dx * dx + dy * dy + dz * dz;
            float mag = dt / (d2 * std::sqrt(d2));
            float mb = c.m * mag, ma = a.m * mag;
            a.vx -= dx * mb; a.vy -= dy * mb; a.vz -= dz * mb;
            c.vx += dx * ma; c.vy += dy * ma; c.vz += dz * ma;
        }
    }
    for (Body &a : b) { a.x += dt * a.vx; a.y += dt * a.vy; a.z += dt * a.vz; }
}
static float energy(const Bodies &b) {
    float e = 0.0f;
    for (size_t i = 0; i < b.size(); i++) {
        const Body &a = b[i];
        e += 0.5f * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz);
        for (size_t j = i + 1; j < b.size(); j++) {
            float dx = a.x - b[j].x, dy = a.y - b[j].y, dz = a.z - b[j].z;
            e -= a.m * b[j].m / std::sqrt(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}
int main(int argc, char **argv) {
    int steps = argc > 1 ? std::atoi(argv[1]) : 5000000;
    Bodies b = {{
    {0.0f, 0.0f, 0.0f, -0.00038766341f, -0.0032753590f, 0.000023935734f, 39.478416f},
    {4.8414316f, -1.1603200f, -0.10362204f, 0.6063264f, 2.8119867f, -0.025218362f, 0.037693676f},
    {8.343367f, 4.124799f, -0.40352342f, -1.0107743f, 1.8256624f, 0.008415761f, 0.011286326f},
    {12.894370f, -15.111151f, -0.22330758f, 1.0827910f, 0.868713f, -0.010832637f, 0.0017237241f},
    {15.379697f, -25.919315f, 0.17925876f, 0.97909075f, 0.59469900f, -0.034755956f, 0.002033687f},
    }};
    for (int i = 0; i < steps; i++) advance(b, 0.01f);
    std::printf("%lld\n", (long long)((double)energy(b) * 1000000.0));
}
