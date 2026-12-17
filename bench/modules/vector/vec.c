// vector workloads in C with small structs passed by value; see vec.fdg.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { double x, y, z; } V3;
typedef struct { double x, y, z, w; } Q;
typedef struct { double m[16]; } M4; // column-major

static V3 v3(double x, double y, double z) { return (V3){x, y, z}; }
static V3 add(V3 a, V3 b) { return v3(a.x + b.x, a.y + b.y, a.z + b.z); }
static V3 sub(V3 a, V3 b) { return v3(a.x - b.x, a.y - b.y, a.z - b.z); }
static V3 scale(V3 a, double s) { return v3(a.x * s, a.y * s, a.z * s); }
static double dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 cross(V3 a, V3 b) { return v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static V3 normalize(V3 a) { double l = sqrt(dot(a, a)); return l == 0 ? a : scale(a, 1.0 / l); }

static M4 matmul(M4 a, M4 b) {
    M4 r;
    for (int c = 0; c < 4; c++)
        for (int k = 0; k < 4; k++)
            r.m[c * 4 + k] = a.m[0 * 4 + k] * b.m[c * 4 + 0] + a.m[1 * 4 + k] * b.m[c * 4 + 1] + a.m[2 * 4 + k] * b.m[c * 4 + 2] + a.m[3 * 4 + k] * b.m[c * 4 + 3];
    return r;
}
static M4 translation(V3 v) { M4 r = {{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, v.x, v.y, v.z, 1}}; return r; }
static M4 rotation(Q q) {
    double x2 = q.x + q.x, y2 = q.y + q.y, z2 = q.z + q.z;
    double xx = q.x * x2, xy = q.x * y2, xz = q.x * z2, yy = q.y * y2, yz = q.y * z2, zz = q.z * z2;
    double wx = q.w * x2, wy = q.w * y2, wz = q.w * z2;
    M4 r = {{1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1}};
    return r;
}
static M4 perspective(double fov, double aspect, double n, double f) {
    double t = 1.0 / tan(fov * 0.5), r = 1.0 / (n - f);
    M4 m = {{t / aspect, 0, 0, 0, 0, t, 0, 0, 0, 0, (n + f) * r, -1, 0, 0, 2.0 * n * f * r, 0}};
    return m;
}
static M4 look_at(V3 eye, V3 target, V3 up) {
    V3 f = normalize(sub(target, eye)), s = normalize(cross(f, up)), u = cross(s, f);
    M4 m = {{s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -dot(s, eye), -dot(u, eye), dot(f, eye), 1}};
    return m;
}
static Q axis_angle(V3 a, double angle) { double s = sin(angle * 0.5); return (Q){a.x * s, a.y * s, a.z * s, cos(angle * 0.5)}; }
static V3 transform_point(const M4 *m, V3 p) {
    const double *a = m->m;
    double x = a[0] * p.x + a[4] * p.y + a[8] * p.z + a[12];
    double y = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13];
    double z = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14];
    double w = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15];
    if (w == 1.0 || w == 0.0) return v3(x, y, z);
    return v3(x / w, y / w, z / w);
}

static void particles(int n, int steps) {
    V3 *pos = malloc(sizeof(V3) * n), *vel = malloc(sizeof(V3) * n);
    for (int i = 0; i < n; i++) {
        double f = i;
        pos[i] = v3(f * 0.001, 1.0 + f * 0.0001, -f * 0.002);
        vel[i] = v3(1.0, f * 0.0003, 0.5);
    }
    V3 g = v3(0, -9.81, 0);
    double dt = 0.001;
    for (int s = 0; s < steps; s++)
        for (int i = 0; i < n; i++) {
            V3 v = add(vel[i], scale(g, dt));
            v = sub(v, scale(normalize(v), 0.01 * dt * dot(v, v)));
            V3 p = add(pos[i], scale(v, dt));
            if (p.y < 0) { p = v3(p.x, -p.y, p.z); v = v3(v.x, -v.y * 0.9, v.z); }
            vel[i] = v;
            pos[i] = p;
        }
    V3 sum = v3(0, 0, 0);
    for (int i = 0; i < n; i++) sum = add(sum, pos[i]);
    printf("%lld %lld %lld\n", (long long)(sum.x * 1000.0), (long long)(sum.y * 1000.0), (long long)(sum.z * 1000.0));
}

static void transform(int n, int frames) {
    V3 *pts = malloc(sizeof(V3) * n);
    for (int i = 0; i < n; i++) pts[i] = v3(i * 0.0001 - 5.0, (i % 100) * 0.1 - 5.0, (i % 37) * 0.2 - 3.0);
    V3 axis = normalize(v3(0.3, 1.0, 0.2));
    M4 proj = perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
    double acc = 0;
    for (int fr = 0; fr < frames; fr++) {
        double t = fr * 0.01;
        M4 model = matmul(translation(v3(0, 0, -10.0 - t)), rotation(axis_angle(axis, t)));
        M4 view = look_at(v3(t, 2.0, 5.0), v3(0, 0, -10.0), v3(0, 1, 0));
        M4 mvp = matmul(proj, matmul(view, model));
        for (int i = 0; i < n; i++) {
            V3 r = transform_point(&mvp, pts[i]);
            acc += r.x + r.y + r.z;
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
