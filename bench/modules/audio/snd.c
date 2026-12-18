// audio workloads in C with plain loops over float samples; see snd.fdg.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define RATE 44100

static void tone(float *out, long n, double freq, int shape) {
    double step = freq / RATE, ph = 0;
    for (long i = 0; i < n; i++) {
        double v;
        switch (shape) {
        case 1: v = ph < 0.5 ? 1 : -1; break;
        case 2: v = 2 * ph - 1; break;
        case 3: v = ph < 0.5 ? 4 * ph - 1 : 3 - 4 * ph; break;
        default: v = sin(2 * M_PI * ph);
        }
        out[i] = (float)v;
        ph += step;
        ph -= floor(ph);
    }
}
static long long total(const float *s, long n) {
    double t = 0;
    for (long i = 0; i < n; i++) t += s[i];
    return (long long)(t * 1000.0);
}
// mono src into stereo dst from frame at
static void mix(float *dst, long dframes, const float *src, long sframes, long at, float g) {
    long end = at + sframes > dframes ? dframes - at : sframes;
    for (long f = 0; f < end; f++) {
        dst[(at + f) * 2] += src[f] * g;
        dst[(at + f) * 2 + 1] += src[f] * g;
    }
}

int main(int argc, char **argv) {
    int n = atoi(argv[2]);
    float *buf = malloc(sizeof(float) * RATE);
    if (strcmp(argv[1], "tones") == 0) {
        long long t = 0;
        for (int i = 0; i < n; i++) {
            tone(buf, RATE, 100.0 + (i % 50) * 10.0, i % 4);
            t += total(buf, RATE);
        }
        printf("%lld\n", t);
        return 0;
    }
    float *parts[8];
    for (int i = 0; i < 8; i++) { parts[i] = malloc(sizeof(float) * RATE); tone(parts[i], RATE, 220.0 + i * 55.0, i % 4); }
    long frames = (long)RATE * 60;
    float *track = calloc(frames * 2, sizeof(float));
    for (int i = 0; i < n; i++) {
        double at = (i % 59) + (i % 7) * 0.1;
        mix(track, frames, parts[i % 8], RATE, (long)floor(at * RATE + 0.5), 0.01f);
    }
    for (long i = 0; i < frames * 2; i++) track[i] *= 0.5f;
    printf("%lld\n", total(track, frames * 2));
    return 0;
}
