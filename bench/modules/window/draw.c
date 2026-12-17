// window workloads in C on an RGBA framebuffer, with the same drawing rules as Fledge's; see draw.fdg.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define W 1280
#define H 720

static unsigned char px[W * H * 4];

static void put(unsigned char *p, uint32_t c) { p[0] = c >> 16; p[1] = c >> 8; p[2] = c; p[3] = 255; }
static void rect(int x, int y, int rw, int rh, int color) {
    int x0 = x < 0 ? 0 : x, y0 = y < 0 ? 0 : y, x1 = x + rw > W ? W : x + rw, y1 = y + rh > H ? H : y + rh;
    if (x0 >= x1 || y0 >= y1) return;
    unsigned char q[4];
    uint32_t v;
    put(q, (uint32_t)color);
    memcpy(&v, q, 4);
    for (int r = y0; r < y1; r++) {
        uint32_t *row = (uint32_t *)(px + ((size_t)r * W + x0) * 4);
        for (int i = 0; i < x1 - x0; i++) row[i] = v;
    }
}
static void line(int x0, int y0, int x1, int y1, int color) {
    int dx = abs(x1 - x0), dy = -abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1, e = dx + dy;
    for (;;) {
        if (x0 >= 0 && y0 >= 0 && x0 < W && y0 < H) put(px + ((size_t)y0 * W + x0) * 4, (uint32_t)color);
        if (x0 == x1 && y0 == y1) break;
        int e2 = 2 * e;
        if (e2 >= dy) { e += dy; x0 += sx; }
        if (e2 <= dx) { e += dx; y0 += sy; }
    }
}
static void circle(int cx, int cy, int r, int color) {
    for (int dy = -r; dy <= r; dy++) {
        int dx = 0;
        while ((dx + 1) * (dx + 1) + dy * dy <= r * r) dx++;
        if (cy + dy >= 0 && cy + dy < H) rect(cx - dx, cy + dy, 2 * dx + 1, 1, color);
    }
}
static void blit(const unsigned char *src, int sw, int sh, int x, int y) {
    for (int sy = 0; sy < sh; sy++) {
        if (y + sy < 0 || y + sy >= H) continue;
        for (int sx = 0; sx < sw; sx++) {
            if (x + sx < 0 || x + sx >= W) continue;
            const unsigned char *s = src + (sy * sw + sx) * 4;
            unsigned char *d = px + ((size_t)(y + sy) * W + x + sx) * 4;
            unsigned a = s[3], na = 255 - a;
            if (a == 255) { memcpy(d, s, 4); continue; }
            if (a == 0) continue;
            d[0] = (s[0] * a + d[0] * na + 127) / 255;
            d[1] = (s[1] * a + d[1] * na + 127) / 255;
            d[2] = (s[2] * a + d[2] * na + 127) / 255;
            d[3] = a + (d[3] * na + 127) / 255;
        }
    }
}

int main(int argc, char **argv) {
    int frames = atoi(argv[2]), shapes = strcmp(argv[1], "shapes") == 0;
    unsigned char sprite[32 * 32 * 4];
    for (int y = 0; y < 32; y++)
        for (int x = 0; x < 32; x++) {
            unsigned char *p = sprite + (y * 32 + x) * 4;
            p[0] = x * 8; p[1] = y * 8; p[2] = 0x80; p[3] = (x + y) * 4;
        }
    for (int f = 0; f < frames; f++) {
        rect(0, 0, W, H, 0x102030);
        if (shapes) {
            for (int i = 0; i < 300; i++) rect((i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20, 10 + i % 90, 8 + i % 60, i * 0x10101 + f);
            for (int i = 0; i < 100; i++) line((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720, 0xFFFFFF - i);
            for (int i = 0; i < 50; i++) circle((i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30, 0x00FF00 + i * 3);
        } else {
            for (int i = 0; i < 400; i++) blit(sprite, 32, 32, (i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16);
        }
    }
    uint64_t s = 0;
    for (size_t i = 0; i < sizeof px; i++) s = (s * 31 + px[i]) & 0xFFFFFFFFFFull;
    printf("%llu\n", (unsigned long long)s);
    return 0;
}
