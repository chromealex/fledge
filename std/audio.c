// C side of the standard module `audio` (std/audio.fdg): sound generation and mixing. Devices and files are in
// std/lib/miniaudio.c, which is part of the runtime library; the fdgma_ functions below come from there.
#include <math.h>
#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <unistd.h>
#endif

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_path(const char *path, int32_t how);
void tn_cap_need(int32_t kind, const char *what);

// waits us microseconds (Windows: rounded up to milliseconds)
int32_t fdg_audio_sleep(uint32_t us) {
#ifdef _WIN32
    Sleep((us + 999) / 1000);
    return 0;
#else
    return usleep(us);
#endif
}

const char *fdgma_error(void);
int fdgma_play(const float *s, int64_t frames, int channels, int rate);
int fdgma_playing(void);
void fdgma_stop(void);
int64_t fdgma_record(float *s, int64_t frames, int channels, int rate);
void *fdgma_load(const char *path);
int64_t fdgma_sound_frames(void *x);
int fdgma_sound_channels(void *x);
int fdgma_sound_rate(void *x);
void fdgma_sound_take(void *x, float *to);
int fdgma_write_wav(const char *path, const float *s, int64_t frames, int channels, int rate);

const char *fdg_audio_error(void) { return fdgma_error(); }
_Bool fdg_audio_play(const float *s, int64_t frames, int32_t channels, int32_t rate) { tn_cap_need('d', "play sound"); return fdgma_play(s, frames, channels, rate); }
int32_t fdg_audio_playing(void) { return fdgma_playing(); }
void fdg_audio_stop(void) { fdgma_stop(); }
int64_t fdg_audio_record(float *s, int64_t frames, int32_t channels, int32_t rate) { tn_cap_need('d', "record sound"); return fdgma_record(s, frames, channels, rate); }
void *fdg_audio_load(const char *path) { tn_cap_path(path, 0); return fdgma_load(path); }
_Bool fdg_audio_null(const void *p) { return p == 0; }
int64_t fdg_audio_sound_frames(void *x) { return fdgma_sound_frames(x); }
int32_t fdg_audio_sound_channels(void *x) { return fdgma_sound_channels(x); }
int32_t fdg_audio_sound_rate(void *x) { return fdgma_sound_rate(x); }
void fdg_audio_sound_take(void *x, float *to) { fdgma_sound_take(x, to); }
_Bool fdg_audio_write_wav(const char *path, const float *s, int64_t frames, int32_t channels, int32_t rate) { tn_cap_path(path, 1); return fdgma_write_wav(path, s, frames, channels, rate); }

/* sin(2 pi ph) for n phases from 0 to 1 (for others the results are wrong, but nothing breaks). The argument is
   rounded as in sin(6.283185307179586 * ph), then whole half turns are taken off without another rounding, and a
   Taylor series up to x^21 is exact enough for a double. So the floats are those of the C library's sin, and they
   are the same on every system. A plain loop, which the C compiler turns into vector code. */
static void fdg_audio_sines(float *out, const double *ph, int n) {
    for (int i = 0; i < n; i++) {
        double x = 6.283185307179586 * ph[i], half = ph[i] < 0.25 ? 0 : ph[i] < 0.75 ? 1 : 2;
        x = x - half * 3.141592653589793 - half * 1.2246467991473532e-16;
        double z = x * x, p = 1.9572941063391263e-20;
        p = p * z - 8.2206352466243297e-18;
        p = p * z + 2.8114572543455208e-15;
        p = p * z - 7.6471637318198165e-13;
        p = p * z + 1.6059043836821613e-10;
        p = p * z - 2.5052108385441719e-08;
        p = p * z + 2.7557319223985893e-06;
        p = p * z - 1.9841269841269841e-04;
        p = p * z + 8.3333333333333332e-03;
        p = p * z - 1.6666666666666666e-01;
        x = x + x * z * p;
        out[i] = (float)(half == 1 ? -x : x);
    }
}
// n samples of a wave at freq Hz: shape 0 sine, 1 square, 2 saw, 3 triangle; amplitude 1
void fdg_audio_tone(float *out, int64_t n, double freq, int32_t rate, int32_t shape) {
    double step = freq / rate, ph = 0, phs[256];
    for (int64_t at = 0; at < n; at += 256) {
        int m = n - at < 256 ? (int)(n - at) : 256, i = 0;
        if (step >= 0 && step < 1)  // the phase stays below 2, so all that floor can take off is 1, once a period
            while (i < m) {
                do { phs[i++] = ph; ph += step; } while (ph < 1 && i < m);
                if (ph >= 1) ph -= 1;
            }
        for (; i < m; i++) {
            phs[i] = ph;
            ph += step;
            ph -= floor(ph);
        }
        float *o = out + at;
        if (shape == 1) for (i = 0; i < m; i++) o[i] = phs[i] < 0.5 ? 1 : -1;
        else if (shape == 2) for (i = 0; i < m; i++) o[i] = (float)(2 * phs[i] - 1);
        else if (shape == 3) for (i = 0; i < m; i++) o[i] = (float)(phs[i] < 0.5 ? 4 * phs[i] - 1 : 3 - 4 * phs[i]);
        else fdg_audio_sines(o, phs, m);
    }
}

// white noise in -1..1, the same for the same seed (xorshift64*)
void fdg_audio_noise(float *out, int64_t n, int64_t seed) {
    uint64_t x = (uint64_t)seed * 0x9E3779B97F4A7C15ull + 1;
    for (int64_t i = 0; i < n; i++) {
        x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
        out[i] = (float)((double)((x * 0x2545F4914F6CDD1Dull) >> 11) / 9007199254740992.0 * 2 - 1);
    }
}

typedef float fdg_audio_f4 __attribute__((vector_size(16)));
// Adds src times gain into dst from frame `at` on. Mono goes into every channel of dst at full volume. Into mono goes the
// average of all channels: with the gain in f64, where the sum cannot overflow, then rounded to f32 once. Otherwise
// channel goes to channel: what src has too many is left out, what it has too few gets its last one.
void fdg_audio_mix(float *dst, int64_t dframes, int32_t dch, const float *src, int64_t sframes, int32_t sch, int64_t at, double gain) {
    float g = (float)gain;
    if (at >= dframes || at <= -sframes) return; // nothing of src is in dst
    int64_t f0 = at < 0 ? -at : 0, f1 = sframes;
    if (at + f1 > dframes) f1 = dframes - at;
    if (dch == sch) {
        float *d = dst + (at + f0) * dch;
        const float *s = src + f0 * sch;
        for (int64_t i = 0, n = (f1 - f0) * dch; i < n; i++) d[i] += s[i] * g;
        return;
    }
    if (sch == 1 && dch == 2) {
        float *d = dst + (at + f0) * 2;
        int64_t f = f0;
        for (; f + 16 <= f1; f += 16, d += 32)  // 4 samples at a time, each of them twice
            for (int k = 0; k < 16; k += 4) {
                fdg_audio_f4 v, a, b;
                memcpy(&v, src + f + k, 16); memcpy(&a, d + 2 * k, 16); memcpy(&b, d + 2 * k + 4, 16);
                v *= (fdg_audio_f4){ g, g, g, g };
                a += (fdg_audio_f4){ v[0], v[0], v[1], v[1] };
                b += (fdg_audio_f4){ v[2], v[2], v[3], v[3] };
                memcpy(d + 2 * k, &a, 16); memcpy(d + 2 * k + 4, &b, 16);
            }
        for (; f < f1; f++, d += 2) {
            float v = src[f] * g;
            d[0] += v;
            d[1] += v;
        }
        return;
    }
    if (dch == 1) {
        for (int64_t f = f0; f < f1; f++) {
            double sum = 0;
            for (int c = 0; c < sch; c++) sum += src[f * sch + c];
            dst[at + f] += (float)(sum * g / sch);
        }
        return;
    }
    for (int64_t f = f0; f < f1; f++)
        for (int c = 0; c < dch; c++) dst[(at + f) * dch + c] += src[f * sch + (c < sch ? c : sch - 1)] * g;
}

void fdg_audio_gain(float *s, int64_t n, double gain) {
    float g = (float)gain;
    for (int64_t i = 0; i < n; i++) s[i] *= g;
}
