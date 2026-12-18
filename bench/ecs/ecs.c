// The same as ecs.fdg: arrays of structs, changed in place.
#include <stdio.h>
#include <stdlib.h>

typedef struct { double x, y, z; } V3;
typedef struct { V3 pos; double scale; } Transform;
typedef struct { V3 lin; double damp; } Velocity;

static int update(Transform *tr, Velocity *vel, int n, double dt) {
    int bounces = 0;
    for (int i = 0; i < n; i++) {
        vel[i].lin.y -= 9.81 * dt;
        double d = vel[i].damp;
        vel[i].lin.x *= d;
        vel[i].lin.z *= d;
        tr[i].pos.x += vel[i].lin.x * dt;
        tr[i].pos.y += vel[i].lin.y * dt;
        tr[i].pos.z += vel[i].lin.z * dt;
        if (tr[i].pos.y < 0.0) {
            tr[i].pos.y = -tr[i].pos.y;
            vel[i].lin.y = -vel[i].lin.y * 0.9;
            bounces++;
        }
    }
    return bounces;
}

int main(int argc, char **argv) {
    int n = argc > 2 ? atoi(argv[1]) : 100000, k = argc > 2 ? atoi(argv[2]) : 1000;
    Transform *tr = malloc(sizeof(Transform) * n);
    Velocity *vel = malloc(sizeof(Velocity) * n);
    long s = 42;
    for (int i = 0; i < n; i++) {
        s = (s * 1103515245 + 12345) % 2147483648;
        double x = (double)(s % 20000) / 100.0 - 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        double y = (double)(s % 10000) / 100.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        double vx = (double)(s % 2000) / 100.0 - 10.0;
        tr[i] = (Transform){ { x, y, 0.0 }, 1.0 };
        vel[i] = (Velocity){ { vx, 0.0, vx * 0.5 }, 0.999 + (double)(i % 7) / 10000.0 };
    }
    long bounces = 0;
    for (int f = 0; f < k; f++) bounces += update(tr, vel, n, 0.01);
    double cx = 0, cy = 0;
    for (int i = 0; i < n; i++) { cx += tr[i].pos.x; cy += tr[i].pos.y; }
    printf("%ld %ld %ld\n", bounces, (long)(cx / n * 1e6), (long)(cy / n * 1e6));
    free(tr);
    free(vel);
    return 0;
}
