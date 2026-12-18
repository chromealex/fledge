// vector workloads in C with small structs of floats passed by value; see vec.fdg. Sums at the end are double.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { float x, y, z; } V3;
typedef struct { float x, y, z, w; } Q;
typedef struct { float m[16]; } M4; // column-major

static V3 v3(float x, float y, float z) { return (V3){x, y, z}; }
static V3 add(V3 a, V3 b) { return v3(a.x + b.x, a.y + b.y, a.z + b.z); }
static V3 sub(V3 a, V3 b) { return v3(a.x - b.x, a.y - b.y, a.z - b.z); }
static V3 scale(V3 a, float s) { return v3(a.x * s, a.y * s, a.z * s); }
static float dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 cross(V3 a, V3 b) { return v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static V3 normalize(V3 a) { float l = sqrtf(dot(a, a)); return l == 0 ? a : scale(a, 1.0f / l); }

static M4 matmul(M4 a, M4 b) {
    M4 r;
    for (int c = 0; c < 4; c++)
        for (int k = 0; k < 4; k++)
            r.m[c * 4 + k] = a.m[0 * 4 + k] * b.m[c * 4 + 0] + a.m[1 * 4 + k] * b.m[c * 4 + 1] + a.m[2 * 4 + k] * b.m[c * 4 + 2] + a.m[3 * 4 + k] * b.m[c * 4 + 3];
    return r;
}
static M4 translation(V3 v) { M4 r = {{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, v.x, v.y, v.z, 1}}; return r; }
static M4 rotation(Q q) {
    float x2 = q.x + q.x, y2 = q.y + q.y, z2 = q.z + q.z;
    float xx = q.x * x2, xy = q.x * y2, xz = q.x * z2, yy = q.y * y2, yz = q.y * z2, zz = q.z * z2;
    float wx = q.w * x2, wy = q.w * y2, wz = q.w * z2;
    M4 r = {{1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1}};
    return r;
}
static M4 perspective(float fov, float aspect, float n, float f) {
    float t = 1.0f / tanf(fov * 0.5f), r = 1.0f / (n - f);
    M4 m = {{t / aspect, 0, 0, 0, 0, t, 0, 0, 0, 0, (n + f) * r, -1, 0, 0, 2.0f * n * f * r, 0}};
    return m;
}
static M4 look_at(V3 eye, V3 target, V3 up) {
    V3 f = normalize(sub(target, eye)), s = normalize(cross(f, up)), u = cross(s, f);
    M4 m = {{s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -dot(s, eye), -dot(u, eye), dot(f, eye), 1}};
    return m;
}
static Q axis_angle(V3 a, float angle) { float s = sinf(angle * 0.5f); return (Q){a.x * s, a.y * s, a.z * s, cosf(angle * 0.5f)}; }
static V3 transform_point(const M4 *m, V3 p) {
    const float *a = m->m;
    float x = a[0] * p.x + a[4] * p.y + a[8] * p.z + a[12];
    float y = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13];
    float z = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14];
    float w = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15];
    if (w == 1.0f || w == 0.0f) return v3(x, y, z);
    return v3(x / w, y / w, z / w);
}

static void particles(int n, int steps) {
    V3 *pos = malloc(sizeof(V3) * n), *vel = malloc(sizeof(V3) * n);
    for (int i = 0; i < n; i++) {
        float f = i;
        pos[i] = v3(f * 0.001f, 1.0f + f * 0.0001f, -f * 0.002f);
        vel[i] = v3(1.0f, f * 0.0003f, 0.5f);
    }
    V3 g = v3(0, -9.81, 0);
    float dt = 0.001f;
    for (int s = 0; s < steps; s++)
        for (int i = 0; i < n; i++) {
            V3 v = add(vel[i], scale(g, dt));
            v = sub(v, scale(normalize(v), 0.01f * dt * dot(v, v)));
            V3 p = add(pos[i], scale(v, dt));
            if (p.y < 0) { p = v3(p.x, -p.y, p.z); v = v3(v.x, -v.y * 0.9f, v.z); }
            vel[i] = v;
            pos[i] = p;
        }
    double sx = 0, sy = 0, sz = 0;
    for (int i = 0; i < n; i++) { sx += (double)pos[i].x; sy += (double)pos[i].y; sz += (double)pos[i].z; }
    printf("%lld %lld %lld\n", (long long)(sx * 1000.0), (long long)(sy * 1000.0), (long long)(sz * 1000.0));
}

static void transform(int n, int frames) {
    V3 *pts = malloc(sizeof(V3) * n);
    for (int i = 0; i < n; i++) pts[i] = v3(i * 0.0001f - 5.0f, (i % 100) * 0.1f - 5.0f, (i % 37) * 0.2f - 3.0f);
    V3 axis = normalize(v3(0.3f, 1.0f, 0.2f));
    M4 proj = perspective(1.0f, 16.0f / 9.0f, 0.1f, 100.0f);
    double acc = 0;
    for (int fr = 0; fr < frames; fr++) {
        float t = fr * 0.01f;
        M4 model = matmul(translation(v3(0, 0, -10.0f - t)), rotation(axis_angle(axis, t)));
        M4 view = look_at(v3(t, 2.0f, 5.0f), v3(0, 0, -10.0f), v3(0, 1, 0));
        M4 mvp = matmul(proj, matmul(view, model));
        for (int i = 0; i < n; i++) {
            V3 r = transform_point(&mvp, pts[i]);
            acc += (double)(r.x + r.y + r.z);
        }
    }
    printf("%lld\n", (long long)(acc * 1000.0));
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    if (strcmp(argv[1], "particles") == 0) particles(atoi(argv[2]), atoi(argv[3]));
    else transform(atoi(argv[2]), atoi(argv[3]));
    return 0;
}
