// Makes the generated pictures of this folder: images DIR. Integers only and a fixed seed, so the pixels are the same on
// every machine; written with vendor/stb, so that they do not change when Fledge's own encoders do.
#define STB_IMAGE_WRITE_IMPLEMENTATION
#include "stb/stb_image_write.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int w, h; uint8_t *p; } img;
static uint64_t seed;
static uint32_t rnd(uint32_t n) { seed ^= seed >> 12; seed ^= seed << 25; seed ^= seed >> 27; return (uint32_t)((seed * 0x2545F4914F6CDD1Dull) >> 33) % n; }
static img make(int w, int h) { img i = { w, h, calloc((size_t)w * h, 4) }; return i; }
static void set(img i, int x, int y, int r, int g, int b, int a) {
    if (x < 0 || y < 0 || x >= i.w || y >= i.h) return;
    uint8_t *p = i.p + ((size_t)y * i.w + x) * 4;
#define C(v) (uint8_t)((v) < 0 ? 0 : (v) > 255 ? 255 : (v))
    p[0] = C(r); p[1] = C(g); p[2] = C(b); p[3] = C(a);
}
static void rect(img i, int x, int y, int w, int h, uint32_t c) {
    for (int v = y; v < y + h; v++) for (int u = x; u < x + w; u++) set(i, u, v, c >> 16 & 255, c >> 8 & 255, c & 255, 255);
}
// a letter-like shape of 5 x 7 cells, with a soft edge as drawn text has
static void glyph(img i, int x, int y, int size, uint32_t ink, uint32_t paper, int k) {
    static const uint32_t shapes[12] = { 0x1F8C63F, 0x0E8C62E, 0x1E8FA3E, 0x0F8420F, 0x1F87A1F, 0x118FE31, 0x0E4210E, 0x1084A7F, 0x11ADEB1, 0x1F21084, 0x118C62E, 0x1F1111F };
    uint32_t s = shapes[k % 12] * 2654435761u >> 3 | shapes[k % 12];
    for (int v = 0; v < 7 * size; v++)
        for (int u = 0; u < 5 * size; u++) {
            int on = s >> ((v / size * 5 + u / size) % 28) & 1, edge = u % size == 0 || v % size == 0;
            if (!on) continue;
            int t = edge && size > 1 ? 150 : 255, r = 0;
            int c[3];
            for (int q = 16; q >= 0; q -= 8, r++) c[r] = ((int)(ink >> q & 255) * t + (int)(paper >> q & 255) * (255 - t)) / 255;
            set(i, x + u, y + v, c[0], c[1], c[2], 255);
        }
}
static void text(img i, int x, int y, int w, int size, uint32_t ink, uint32_t paper) {
    while (w > 8 * size) {
        int n = 2 + rnd(9);
        for (int k = 0; k < n && w > 8 * size; k++, x += 6 * size, w -= 6 * size) glyph(i, x, y, size, ink, paper, rnd(12));
        x += 4 * size; w -= 4 * size;
    }
}
// value noise at a grid of 2^bits pixels, 0 to 255
static uint32_t lattice(int x, int y, int s) { uint32_t h = (uint32_t)x * 374761393u + (uint32_t)y * 668265263u + (uint32_t)s * 2246822519u; h = (h ^ h >> 13) * 1274126177u; return (h ^ h >> 16) & 255; }
static int noise(int x, int y, int bits, int s) {
    int g = 1 << bits, u = x >> bits, v = y >> bits, fx = ((x & (g - 1)) << 8) >> bits, fy = ((y & (g - 1)) << 8) >> bits;
    fx = fx * fx * (768 - 2 * fx) >> 16; fy = fy * fy * (768 - 2 * fy) >> 16;
    int a = lattice(u, v, s) * (256 - fx) + lattice(u + 1, v, s) * fx, b = lattice(u, v + 1, s) * (256 - fx) + lattice(u + 1, v + 1, s) * fx;
    return (a * (256 - fy) + b * fy) >> 16;
}
static int fractal(int x, int y, int s) { int t = 0; for (int b = 9, w = 128; b > 1; b--, w >>= 1) t += noise(x, y, b, s + b) * w; return t >> 8; }

static img interface(int w, int h) { // windows, lists and text in a few colours
    img i = make(w, h);
    rect(i, 0, 0, w, h, 0xF3F3F6);
    rect(i, 0, 0, w, 28, 0xE2E2E8);
    rect(i, 0, 28, w / 5, h, 0x2B2D3A);
    for (int y = 44; y < h; y += 26) text(i, 16, y, w / 5 - 30, 1 + (y / 26) % 2, 0xC9CBD8, 0x2B2D3A);
    for (int y = 44; y < h - 40; y += 64) {
        int x = w / 5 + 20, cw = w - x - 20;
        rect(i, x, y, cw, 54, 0xD7D7DE);
        rect(i, x + 1, y + 1, cw - 2, 52, 0xFFFFFF);
        rect(i, x + 10, y + 10, 34, 34, 0x4A7DFF + (rnd(6) << 13));
        text(i, x + 56, y + 10, cw / 2, 2, 0x1C1C22, 0xFFFFFF);
        text(i, x + 56, y + 34, cw - 170, 1, 0x6C6C78, 0xFFFFFF);
        rect(i, x + cw - 96, y + 14, 80, 26, rnd(3) ? 0xE9EEFF : 0x2F6BFF);
    }
    return i;
}
static img photo(int w, int h) { // soft shapes, shade from corner to corner, and the noise of a sensor
    img i = make(w, h);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) {
            int f = fractal(x, y, 1), g = fractal(x + 4000, y, 2), sky = y * 160 / h;
            int n = (int)(rnd(9) + rnd(9) + rnd(9)) - 12;
            int m = f > 118 + sky / 4;
            set(i, x, y, (m ? f * 3 / 4 + 40 : 90 + sky / 2) + n, (m ? (f + g) / 2 + 20 : 130 + sky / 3) + n + (int)rnd(3) - 1, (m ? g / 2 + 20 : 200 - sky / 4) + n, 255);
        }
    return i;
}
static img diagram(int w, int h) { // boxes, lines and labels in seven colours, mostly white
    static const uint32_t c[6] = { 0x1F77B4, 0xFF7F0E, 0x2CA02C, 0xD62728, 0x9467BD, 0x8C564B };
    img i = make(w, h);
    rect(i, 0, 0, w, h, 0xFFFFFF);
    for (int x = 0; x < w; x += 80) rect(i, x, 0, 1, h, 0xE6E6E6);
    for (int y = 0; y < h; y += 80) rect(i, 0, y, w, 1, 0xE6E6E6);
    for (int k = 0; k < 6; k++)
        for (int x = 0, y = h / 7 * (k + 1); x < w; x++) { if (x % 24 == 0) y += (int)rnd(25) - 12; rect(i, x, y, 1, 3, c[k]); }
    for (int k = 0; k < w * h / 60000; k++) {
        int x = rnd(w), y = rnd(h);
        rect(i, x, y, 90, 40, c[k % 6]);
        rect(i, x + 2, y + 2, 86, 36, 0xFFFFFF);
        text(i, x + 8, y + 14, 76, 2, 0x000000, 0xFFFFFF);
    }
    return i;
}
static img sprites(int w, int h) { // round things with soft alpha edges on nothing, in cells of 64
    img i = make(w, h);
    for (int cy = 32; cy < h; cy += 64)
        for (int cx = 32; cx < w; cx += 64) {
            int r = 10 + rnd(20), cr = 60 + rnd(190), cg = 60 + rnd(190), cb = 60 + rnd(190);
            for (int y = -32; y < 32; y++)
                for (int x = -32; x < 32; x++) {
                    int d = x * x + y * y, e = r * r;
                    if (d > e + 2 * r) continue;
                    int a = d < e - 2 * r ? 255 : 255 - (d - e + 2 * r) * 255 / (4 * r + 1), l = (x + y) * 60 / (2 * r);
                    if ((x * x + (y + r / 3) * (y + r / 3)) < e / 12) set(i, cx + x, cy + y, 20, 20, 30, 255);
                    else set(i, cx + x, cy + y, cr - l, cg - l, cb - l, a);
                }
        }
    return i;
}
static img gradient(int w, int h) { // smooth, no noise
    img i = make(w, h);
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) set(i, x, y, x * 255 / w, y * 255 / h, (x + y) * 255 / (w + h), 255);
    return i;
}
static img tiles(int w, int h) { // a tile of 48 x 48 again and again
    img i = make(w, h), t = make(48, 48);
    for (int y = 0; y < 48; y++) for (int x = 0; x < 48; x++) { int m = x % 24 < 2 || (y + x / 24 * 12) % 24 < 2 ? 70 : 150 + (int)rnd(40); set(t, x, y, m, m * 3 / 4, m / 2, 255); }
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) memcpy(i.p + ((size_t)y * w + x) * 4, t.p + (y % 48 * 48 + x % 48) * 4, 4);
    free(t.p);
    return i;
}

#ifdef HELD_OUT // the kinds that nobody tuned for
#include HELD_OUT
#endif

static const struct { const char *name; img (*make)(int, int); } KIND[] = {
    { "interface", interface }, { "photo", photo }, { "diagram", diagram }, { "sprites", sprites }, { "gradient", gradient }, { "tiles", tiles },
#ifdef HELD_OUT
    HELD_OUT_KINDS
#endif
};

int main(int argc, char **argv) {
    static const int size[2][2] = { { 1600, 1200 }, { 96, 96 } };
    for (size_t k = 0; k < sizeof KIND / sizeof *KIND; k++)
        for (int s = 0; s < 2; s++) {
            char path[4096];
            seed = 0x9E3779B97F4A7C15ull * (k + 1) + s;
            img i = KIND[k].make(size[s][0], size[s][1]);
            snprintf(path, sizeof path, "%s/%s-%s", argv[1], KIND[k].name, s ? "small.png" : "large.png");
            if (!stbi_write_png(path, i.w, i.h, 4, i.p, i.w * 4)) return 1;
            strcpy(path + strlen(path) - 3, "jpg");
            if (!stbi_write_jpg(path, i.w, i.h, 4, i.p, 90)) return 1;
            free(i.p);
        }
    return 0;
}
