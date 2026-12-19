// Kinds of pictures that were kept from everyone who tuned an encoder until that was finished.
static img scan(int w, int h) { // a grey page from a scanner: text, uneven light, noise of the paper
    img i = make(w, h);
    rect(i, 0, 0, w, h, 0xFFFFFF);
    for (int y = h / 14; y < h - h / 14; y += 22) text(i, w / 12, y, w * 5 / 6, 2, 0x202020, 0xFFFFFF);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) {
            uint8_t *p = i.p + ((size_t)y * w + x) * 4;
            int v = p[0] * (200 + noise(x, y, 8, 9) / 8) / 256 + (int)(rnd(5) + rnd(5)) - 4;
            set(i, x, y, v, v, v, 255);
        }
    return i;
}
static img dither(int w, int h) { // black and white dots in an ordered pattern
    static const uint8_t m[16] = { 0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5 };
    img i = make(w, h);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) { int v = fractal(x, y, 5) > m[y % 4 * 4 + x % 4] * 16 + 8 ? 255 : 0; set(i, x, y, v, v, v, 255); }
    return i;
}
static img heatmap(int w, int h) { // blocks of 7 x 7 in a scale of 64 colours
    img i = make(w, h);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) { int v = noise(x / 7, y / 7, 4, 3) / 4 + (int)(lattice(x / 7, y / 7, 4) % 5); set(i, x, y, v * 4, v * v / 16, 160 - v * 2, 255); }
    return i;
}
static img night(int w, int h) { // a dark photo: strong noise by channel, few bright lights
    img i = make(w, h);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) {
            int b = fractal(x + 900, y + 300, 11) / 6, l = lattice(x / 40, y / 40, 7) > 247 ? 190 : 0;
            int dx = x % 40 - 20, dy = y % 40 - 20, g = l ? l * 40 / (40 + dx * dx + dy * dy) : 0;
            set(i, x, y, b + g + (int)(rnd(17) + rnd(17)) - 16, b + g * 3 / 4 + (int)rnd(13) - 6, b + 12 + g / 3 + (int)(rnd(21) + rnd(21)) - 20, 255);
        }
    return i;
}
static img terminal(int w, int h) { // coloured text on black
    static const uint32_t c[5] = { 0xD0D0D0, 0x5FD75F, 0xFFAF5F, 0x5FAFFF, 0xFF5F87 };
    img i = make(w, h);
    rect(i, 0, 0, w, h, 0x101014);
    for (int y = 6; y < h - 16; y += 18)
        for (int x = 8 + 24 * rnd(4), n = rnd(7); n > 0; n--) { int l = 60 + rnd(260); if (x + l > w) break; text(i, x, y, l, 2, c[rnd(5)], 0x101014); x += l; }
    return i;
}
#define HELD_OUT_KINDS { "scan", scan }, { "dither", dither }, { "heatmap", heatmap }, { "night", night }, { "terminal", terminal },
