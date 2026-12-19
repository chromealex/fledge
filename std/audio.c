// C side of the standard module `audio` (std/audio.fdg): sound generation and mixing. Devices and files are in
// std/lib/miniaudio.c, which is part of the runtime library; the fdgma_ functions below come from there.
#include <math.h>
#include <stdint.h>
#if defined(__aarch64__)
#include <arm_neon.h>
#endif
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

// n samples of a wave at freq Hz: shape 0 sine, 1 square, 2 saw, 3 triangle; amplitude 1
void fdg_audio_tone(float *out, int64_t n, double freq, int32_t rate, int32_t shape) {
    double step = freq / rate, ph = 0;
    for (int64_t i = 0; i < n; i++) {
        double v;
        switch (shape) {
        case 1: v = ph < 0.5 ? 1 : -1; break;
        case 2: v = 2 * ph - 1; break;
        case 3: v = ph < 0.5 ? 4 * ph - 1 : 3 - 4 * ph; break;
        default: v = sin(6.283185307179586 * ph);
        }
        out[i] = (float)v;
        ph += step;
        ph -= floor(ph);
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

// adds src times gain into dst from frame `at` on; mono goes into every channel of dst
void fdg_audio_mix(float *dst, int64_t dframes, int32_t dch, const float *src, int64_t sframes, int32_t sch, int64_t at, double gain) {
    float g = (float)gain;
    int64_t f0 = at < 0 ? -at : 0, f1 = sframes;
    if (at + f1 > dframes) f1 = dframes - at;
    if (dch == sch) {
        float *d = dst + (at + f0) * dch;
        const float *s = src + f0 * sch;
        for (int64_t i = 0, n = (f1 - f0) * dch; i < n; i++) d[i] += s[i] * g;
        return;
    }
    if (sch == 1 && dch == 2) {
        // mono into stereo, 8 frames at a time on ARM64 (the same operations as the loop below)
        float *d = dst + (at + f0) * 2;
        const float *s = src + f0;
        int64_t n = f1 - f0, f = 0;
#if defined(__aarch64__)
        float32x4_t gv = vdupq_n_f32(g);
        for (; f + 8 <= n; f += 8) {
            float32x4_t a = vmulq_f32(vld1q_f32(s + f), gv), b = vmulq_f32(vld1q_f32(s + f + 4), gv);
            float32x4x2_t x = vld2q_f32(d + 2 * f), y = vld2q_f32(d + 2 * f + 8);
            x.val[0] = vaddq_f32(x.val[0], a); x.val[1] = vaddq_f32(x.val[1], a);
            y.val[0] = vaddq_f32(y.val[0], b); y.val[1] = vaddq_f32(y.val[1], b);
            vst2q_f32(d + 2 * f, x);
            vst2q_f32(d + 2 * f + 8, y);
        }
#endif
        for (; f < n; f++) {
            float v = s[f] * g;
            d[2 * f] += v;
            d[2 * f + 1] += v;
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
