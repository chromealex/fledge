// The vendored miniaudio (vendor/miniaudio, public domain or MIT-0) and the part of the standard module `audio`
// that needs it: one playback device that mixes the sounds playing, recording, and reading and writing files.
// Part of the runtime library only; std/audio.c declares the fdgma_ functions. miniaudio loads the system's
// audio libraries (CoreAudio, ALSA, PulseAudio) itself when a device opens, so nothing extra is linked.
// FLEDGE_AUDIO=null in the environment uses a device without sound, for tests.
#define MINIAUDIO_IMPLEMENTATION
#define MA_NO_ENGINE
#define MA_NO_NODE_GRAPH
#define MA_NO_RESOURCE_MANAGER
#define MA_NO_GENERATION
#include "miniaudio/miniaudio.h"
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static _Thread_local char fdgma_err[256];
const char *fdgma_error(void) { return fdgma_err; }
static void fdgma_fail(const char *what, ma_result r) {
    snprintf(fdgma_err, sizeof fdgma_err, "%s: %s", what, ma_result_description(r));
}

typedef struct { float *s; int64_t frames; int channels; double pos, step; } fdgma_voice;
#define FDGMA_VOICES 64
static fdgma_voice fdgma_voices[FDGMA_VOICES];
static int fdgma_count;
static volatile ma_spinlock fdgma_lock;
static ma_context fdgma_ctx;
static ma_device fdgma_dev;
static int fdgma_state; // 0 closed, 1 open, -1 failed

static ma_result fdgma_context(void) {
    static int ready = 0;
    static ma_result res;
    if (ready) return res;
    const char *e = getenv("FLEDGE_AUDIO");
    ma_backend null[] = { ma_backend_null };
    res = e && strcmp(e, "null") == 0 ? ma_context_init(null, 1, NULL, &fdgma_ctx) : ma_context_init(NULL, 0, NULL, &fdgma_ctx);
    ready = 1;
    return res;
}

// Adds the playing sounds to the output; a sound of another rate is resampled linearly, mono goes to all channels.
static void fdgma_out(ma_device *d, void *output, const void *input, ma_uint32 frames) {
    (void)input;
    float *o = output;
    int ch = (int)d->playback.channels;
    memset(o, 0, sizeof(float) * frames * ch);
    ma_spinlock_lock(&fdgma_lock);
    for (int v = 0; v < fdgma_count; v++) {
        fdgma_voice *x = &fdgma_voices[v];
        for (ma_uint32 f = 0; f < frames; f++) {
            int64_t i = (int64_t)x->pos;
            if (i >= x->frames) break;
            double t = x->pos - (double)i;
            int64_t j = i + 1 < x->frames ? i + 1 : i;
            for (int c = 0; c < ch; c++) {
                int sc = c < x->channels ? c : x->channels - 1;
                float a = x->s[i * x->channels + sc], b = x->s[j * x->channels + sc];
                o[f * ch + c] += a + (b - a) * (float)t;
            }
            x->pos += x->step;
        }
    }
    // drop the sounds that ended
    int k = 0;
    for (int v = 0; v < fdgma_count; v++) {
        if ((int64_t)fdgma_voices[v].pos >= fdgma_voices[v].frames) free(fdgma_voices[v].s);
        else fdgma_voices[k++] = fdgma_voices[v];
    }
    fdgma_count = k;
    ma_spinlock_unlock(&fdgma_lock);
    for (ma_uint32 i = 0; i < frames * (ma_uint32)ch; i++) o[i] = o[i] > 1 ? 1 : o[i] < -1 ? -1 : o[i];
}

static int fdgma_open(void) {
    if (fdgma_state) return fdgma_state > 0;
    ma_result r = fdgma_context();
    if (r != MA_SUCCESS) { fdgma_fail("no audio", r); fdgma_state = -1; return 0; }
    ma_device_config c = ma_device_config_init(ma_device_type_playback);
    c.playback.format = ma_format_f32;
    c.playback.channels = 2;
    c.sampleRate = 0; // the device's own
    c.dataCallback = fdgma_out;
    if ((r = ma_device_init(&fdgma_ctx, &c, &fdgma_dev)) != MA_SUCCESS) { fdgma_fail("no audio device", r); fdgma_state = -1; return 0; }
    if ((r = ma_device_start(&fdgma_dev)) != MA_SUCCESS) { fdgma_fail("audio device does not start", r); ma_device_uninit(&fdgma_dev); fdgma_state = -1; return 0; }
    fdgma_state = 1;
    return 1;
}

// Starts playing a copy of the samples; 0 when there is no device or 64 sounds play already.
int fdgma_play(const float *s, int64_t frames, int channels, int rate) {
    if (frames <= 0 || channels <= 0 || rate <= 0) return 1;
    if (!fdgma_open()) return 0;
    float *copy = malloc(sizeof(float) * (size_t)(frames * channels));
    if (!copy) { snprintf(fdgma_err, sizeof fdgma_err, "out of memory"); return 0; }
    memcpy(copy, s, sizeof(float) * (size_t)(frames * channels));
    ma_spinlock_lock(&fdgma_lock);
    int ok = fdgma_count < FDGMA_VOICES;
    if (ok) fdgma_voices[fdgma_count++] = (fdgma_voice){ copy, frames, channels, 0, (double)rate / fdgma_dev.sampleRate };
    ma_spinlock_unlock(&fdgma_lock);
    if (!ok) { free(copy); snprintf(fdgma_err, sizeof fdgma_err, "64 sounds play already"); }
    return ok;
}
int fdgma_playing(void) {
    ma_spinlock_lock(&fdgma_lock);
    int n = fdgma_count;
    ma_spinlock_unlock(&fdgma_lock);
    return n;
}
void fdgma_stop(void) {
    ma_spinlock_lock(&fdgma_lock);
    for (int v = 0; v < fdgma_count; v++) free(fdgma_voices[v].s);
    fdgma_count = 0;
    ma_spinlock_unlock(&fdgma_lock);
}

typedef struct { float *s; int64_t frames, have; int channels; ma_event done; } fdgma_rec;
static void fdgma_in(ma_device *d, void *output, const void *input, ma_uint32 frames) {
    (void)output;
    fdgma_rec *r = d->pUserData;
    int64_t n = r->frames - r->have < frames ? r->frames - r->have : frames;
    if (n > 0) {
        memcpy(r->s + r->have * r->channels, input, sizeof(float) * (size_t)(n * r->channels));
        r->have += n;
        if (r->have == r->frames) ma_event_signal(&r->done);
    }
}
// Records `frames` frames from the default input into s; returns the frames recorded, -1 on failure.
int64_t fdgma_record(float *s, int64_t frames, int channels, int rate) {
    ma_result r = fdgma_context();
    if (r != MA_SUCCESS) { fdgma_fail("no audio", r); return -1; }
    fdgma_rec rec = { s, frames, 0, channels };
    ma_event_init(&rec.done);
    ma_device_config c = ma_device_config_init(ma_device_type_capture);
    c.capture.format = ma_format_f32;
    c.capture.channels = (ma_uint32)channels;
    c.sampleRate = (ma_uint32)rate;
    c.dataCallback = fdgma_in;
    c.pUserData = &rec;
    ma_device dev;
    if ((r = ma_device_init(&fdgma_ctx, &c, &dev)) != MA_SUCCESS) { fdgma_fail("no input device", r); ma_event_uninit(&rec.done); return -1; }
    if ((r = ma_device_start(&dev)) != MA_SUCCESS) { fdgma_fail("input device does not start", r); ma_device_uninit(&dev); ma_event_uninit(&rec.done); return -1; }
    if (frames > 0) ma_event_wait(&rec.done);
    ma_device_uninit(&dev);
    ma_event_uninit(&rec.done);
    return rec.have;
}

// A decoded file: WAV, FLAC or MP3, as floats. NULL on failure.
typedef struct { float *s; int64_t frames; int channels, rate; } fdgma_sound;
// All bytes of a pipe, which the decoders cannot read because they go back and forth; NULL for a file.
// At most 2 GB, like fs.read.
static void *fdgma_pipe(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    if (ftell(f) >= 0 && fseek(f, 0, SEEK_CUR) == 0) { fclose(f); return 0; }
    size_t n = 0, cap = 1 << 16, k;
    char *m = malloc(cap);
    while (m && n <= INT32_MAX && (k = fread(m + n, 1, cap - n, f)) > 0) {
        n += k;
        if (n < cap) continue;
        char *more = realloc(m, cap *= 2);
        if (!more) free(m);
        m = more;
    }
    fclose(f);
    *len = n;
    if (m && n <= INT32_MAX) return m;
    snprintf(fdgma_err, sizeof fdgma_err, "%s: %s", path, m ? "too long" : "out of memory");
    free(m);
    *len = SIZE_MAX;
    return 0;
}
void *fdgma_load(const char *path) {
    ma_decoder dec;
    ma_decoder_config c = ma_decoder_config_init(ma_format_f32, 0, 0);
    size_t n = 0;
    void *all = fdgma_pipe(path, &n);
    if (n == SIZE_MAX) return 0;
    ma_result r = all ? ma_decoder_init_memory(all, n, &c, &dec) : ma_decoder_init_file(path, &c, &dec);
    if (r != MA_SUCCESS) { free(all); fdgma_fail(path, r); return 0; }
    fdgma_sound *x = calloc(1, sizeof *x);
    x->channels = (int)dec.outputChannels;
    x->rate = (int)dec.outputSampleRate;
    int64_t cap = 1 << 16;
    x->s = malloc(sizeof(float) * (size_t)(cap * x->channels));
    for (;;) {
        if (x->frames == cap) { cap *= 2; x->s = realloc(x->s, sizeof(float) * (size_t)(cap * x->channels)); }
        ma_uint64 got = 0;
        r = ma_decoder_read_pcm_frames(&dec, x->s + x->frames * x->channels, (ma_uint64)(cap - x->frames), &got);
        x->frames += (int64_t)got;
        if (r != MA_SUCCESS || got == 0) break;
    }
    ma_decoder_uninit(&dec);
    free(all);
    if (x->frames * x->channels > 2147483647) { free(x->s); free(x); snprintf(fdgma_err, sizeof fdgma_err, "%s: too long", path); return 0; }
    fdgma_err[0] = 0;
    return x;
}
int64_t fdgma_sound_frames(fdgma_sound *x) { return x->frames; }
int fdgma_sound_channels(fdgma_sound *x) { return x->channels; }
int fdgma_sound_rate(fdgma_sound *x) { return x->rate; }
void fdgma_sound_take(fdgma_sound *x, float *to) {
    if (x->frames) memcpy(to, x->s, sizeof(float) * (size_t)(x->frames * x->channels));
    free(x->s);
    free(x);
}

// Writes a 16-bit WAV file; 0 on failure.
// miniaudio's own file writing does not tell when the end of a file could not be written: closing gives no result.
typedef struct { FILE *f; int err; } fdgma_file;
static ma_result fdgma_put(ma_encoder *e, const void *p, size_t n, size_t *done) {
    fdgma_file *o = e->pUserData;
    size_t k = fwrite(p, 1, n, o->f);
    if (k < n && !o->err) o->err = errno ? errno : EIO;
    if (done) *done = k;
    return k < n ? MA_IO_ERROR : MA_SUCCESS;
}
static ma_result fdgma_seek(ma_encoder *e, ma_int64 to, ma_seek_origin from) {
    fdgma_file *o = e->pUserData;
    // only places in the header
    if (fseek(o->f, (long)to, from == ma_seek_origin_start ? SEEK_SET : from == ma_seek_origin_end ? SEEK_END : SEEK_CUR) == 0) return MA_SUCCESS;
    if (!o->err) o->err = errno ? errno : EIO;
    return MA_BAD_SEEK;
}
int fdgma_write_wav(const char *path, const float *s, int64_t frames, int channels, int rate) {
    ma_encoder enc;
    ma_encoder_config c = ma_encoder_config_init(ma_encoding_format_wav, ma_format_s16, (ma_uint32)channels, (ma_uint32)rate);
    fdgma_file o = { fopen(path, "wb"), 0 };
    if (!o.f) { snprintf(fdgma_err, sizeof fdgma_err, "%s: %s", path, strerror(errno)); return 0; }
    ma_result r = ma_encoder_init(fdgma_put, fdgma_seek, &o, &c, &enc);
    if (r != MA_SUCCESS) { fclose(o.f); fdgma_fail(path, r); return 0; }
    int16_t buf[4096];
    int64_t n = frames * channels, at = 0;
    while (at < n && r == MA_SUCCESS) {
        int64_t k = n - at < 4096 - 4096 % channels ? n - at : 4096 - 4096 % channels;
        for (int64_t i = 0; i < k; i++) {
            float v = s[at + i] * 32767.0f;
            buf[i] = (int16_t)(v > 32767 ? 32767 : v < -32768 ? -32768 : (v < 0 ? v - 0.5f : v + 0.5f));
        }
        r = ma_encoder_write_pcm_frames(&enc, buf, (ma_uint64)(k / channels), NULL);
        at += k;
    }
    ma_encoder_uninit(&enc); // writes the sizes into the header
    if (fclose(o.f) != 0 && !o.err) o.err = errno ? errno : EIO;
    if (o.err) { snprintf(fdgma_err, sizeof fdgma_err, "%s: %s", path, strerror(o.err)); return 0; }
    if (r != MA_SUCCESS) { fdgma_fail(path, r); return 0; }
    fdgma_err[0] = 0;
    return 1;
}
