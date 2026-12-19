// C side of the standard module `window` (std/window.fdg): drawing on RGBA pixels, and a real window through
// SDL2, which is loaded with dlopen when a window opens. Drawing and offscreen windows need no SDL.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifndef _WIN32
#include <dlfcn.h>
#include <time.h>
#else
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#define NOUSER // CreateWindow is a macro there; another module may have included it before, hence the brackets below
#define NOGDI
#include <windows.h>
#define dlopen(name, mode) ((void *)LoadLibraryA(name))
#define dlsym(lib, name) ((void *)GetProcAddress((HMODULE)(lib), name))
#endif

// ---- drawing; colours are 0xRRGGBB, opaque ----
static inline void fdg_window_put(unsigned char *p, uint32_t c) {
    p[0] = (unsigned char)(c >> 16); p[1] = (unsigned char)(c >> 8); p[2] = (unsigned char)c; p[3] = 255;
}
static inline uint32_t fdg_window_word(int32_t color) {
    unsigned char q[4];
    uint32_t v;
    fdg_window_put(q, (uint32_t)color);
    memcpy(&v, q, 4);
    return v;
}
// n pixels of colour v from p on
static inline void fdg_window_span(unsigned char *p, size_t n, uint32_t v) {
    uint64_t two = (uint64_t)v << 32 | v, b[4] = { two, two, two, two };
    for (; n >= 8; n -= 8, p += 32) memcpy(p, b, 32);
    for (; n; n--, p += 4) memcpy(p, &v, 4);
}
void fdg_window_rect(unsigned char *px, int32_t w, int32_t h, int32_t x, int32_t y, int32_t rw, int32_t rh, int32_t color) {
    int64_t x0 = x < 0 ? 0 : x, y0 = y < 0 ? 0 : y, x1 = (int64_t)x + rw, y1 = (int64_t)y + rh;
    if (x1 > w) x1 = w;
    if (y1 > h) y1 = h;
    if (x0 >= x1) return;
    uint32_t v = fdg_window_word(color);
    for (int64_t r = y0; r < y1; r++) fdg_window_span(px + ((size_t)r * w + x0) * 4, (size_t)(x1 - x0), v);
}
void fdg_window_clear(unsigned char *px, int32_t w, int32_t h, int32_t color) { fdg_window_rect(px, w, h, 0, 0, w, h, color); }
void fdg_window_pixel(unsigned char *px, int32_t w, int32_t h, int32_t x, int32_t y, int32_t color) {
    if (x >= 0 && y >= 0 && x < w && y < h) fdg_window_put(px + ((size_t)y * w + x) * 4, (uint32_t)color);
}
void fdg_window_line(unsigned char *px, int32_t w, int32_t h, int32_t x0, int32_t y0, int32_t x1, int32_t y1, int32_t color) {
    int64_t dx = llabs((int64_t)x1 - x0), dy = -llabs((int64_t)y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1, e = dx + dy;
    int64_t x = x0, y = y0;
    if (x0 >= 0 && y0 >= 0 && x0 < w && y0 < h && x1 >= 0 && y1 >= 0 && x1 < w && y1 < h) {  // all inside: no checks
        unsigned char *p = px + ((size_t)y0 * w + x0) * 4;
        int64_t row = sy * w * 4, n = dx > -dy ? dx : -dy;  // each step moves along the longer side
        uint32_t v = fdg_window_word(color);
        memcpy(p, &v, 4);
        for (; n > 0; n--) {
            int64_t e2 = 2 * e, a = -(int64_t)(e2 >= dy), b = -(int64_t)(e2 <= dx);
            e += (dy & a) + (dx & b);
            p += (sx * 4 & a) + (row & b);
            memcpy(p, &v, 4);
        }
        return;
    }
    for (;;) {
        if (x >= 0 && y >= 0 && x < w && y < h) fdg_window_put(px + ((size_t)y * w + x) * 4, (uint32_t)color);
        if (x == x1 && y == y1) break;
        int64_t e2 = 2 * e;
        if (e2 >= dy) { e += dy; x += sx; }
        if (e2 <= dx) { e += dx; y += sy; }
    }
}
void fdg_window_circle(unsigned char *px, int32_t w, int32_t h, int32_t cx, int32_t cy, int32_t r, int32_t color) {
    if (r < 0) return;
    uint32_t v = fdg_window_word(color);
    int64_t dx = 0, rr = (int64_t)r * r;
    for (int64_t dy = -(int64_t)r; dy <= 0; dy++) {  // the rows above and below the middle alike; dx only grows
        while ((dx + 1) * (dx + 1) + dy * dy <= rr) dx++;
        int64_t x0 = cx - dx < 0 ? 0 : cx - dx, x1 = cx + dx + 1 > w ? w : cx + dx + 1, up = cy + dy, down = cy - dy;
        if (x0 >= x1) continue;
        if (up >= 0 && up < h) fdg_window_span(px + ((size_t)up * w + x0) * 4, (size_t)(x1 - x0), v);
        if (dy && down >= 0 && down < h) fdg_window_span(px + ((size_t)down * w + x0) * 4, (size_t)(x1 - x0), v);
    }
}
static const unsigned char fdg_window_font[95][7] = {
    {0x00,0x00,0x00,0x00,0x00,0x00,0x00}, {0x04,0x04,0x04,0x04,0x04,0x00,0x04}, {0x0a,0x0a,0x00,0x00,0x00,0x00,0x00}, {0x0a,0x1f,0x0a,0x0a,0x0a,0x1f,0x0a}, {0x04,0x0f,0x14,0x0e,0x05,0x1e,0x04}, {0x18,0x19,0x02,0x04,0x08,0x13,0x03},
    {0x0c,0x12,0x14,0x08,0x15,0x12,0x0d}, {0x04,0x04,0x00,0x00,0x00,0x00,0x00}, {0x02,0x04,0x08,0x08,0x08,0x04,0x02}, {0x08,0x04,0x02,0x02,0x02,0x04,0x08}, {0x00,0x04,0x15,0x0e,0x15,0x04,0x00}, {0x00,0x04,0x04,0x1f,0x04,0x04,0x00},
    {0x00,0x00,0x00,0x00,0x04,0x04,0x08}, {0x00,0x00,0x00,0x1f,0x00,0x00,0x00}, {0x00,0x00,0x00,0x00,0x00,0x00,0x04}, {0x00,0x01,0x02,0x04,0x08,0x10,0x00}, {0x0e,0x11,0x13,0x15,0x19,0x11,0x0e}, {0x04,0x0c,0x04,0x04,0x04,0x04,0x0e},
    {0x0e,0x11,0x01,0x02,0x04,0x08,0x1f}, {0x1f,0x02,0x04,0x02,0x01,0x11,0x0e}, {0x02,0x06,0x0a,0x12,0x1f,0x02,0x02}, {0x1f,0x10,0x1e,0x01,0x01,0x11,0x0e}, {0x06,0x08,0x10,0x1e,0x11,0x11,0x0e}, {0x1f,0x01,0x02,0x04,0x08,0x08,0x08},
    {0x0e,0x11,0x11,0x0e,0x11,0x11,0x0e}, {0x0e,0x11,0x11,0x0f,0x01,0x02,0x0c}, {0x00,0x04,0x00,0x00,0x00,0x04,0x00}, {0x00,0x04,0x00,0x00,0x04,0x04,0x08}, {0x02,0x04,0x08,0x10,0x08,0x04,0x02}, {0x00,0x00,0x1f,0x00,0x1f,0x00,0x00},
    {0x08,0x04,0x02,0x01,0x02,0x04,0x08}, {0x0e,0x11,0x01,0x02,0x04,0x00,0x04}, {0x0e,0x11,0x01,0x0d,0x15,0x15,0x0e}, {0x0e,0x11,0x11,0x1f,0x11,0x11,0x11}, {0x1e,0x11,0x11,0x1e,0x11,0x11,0x1e}, {0x0e,0x11,0x10,0x10,0x10,0x11,0x0e},
    {0x1c,0x12,0x11,0x11,0x11,0x12,0x1c}, {0x1f,0x10,0x10,0x1e,0x10,0x10,0x1f}, {0x1f,0x10,0x10,0x1e,0x10,0x10,0x10}, {0x0e,0x11,0x10,0x17,0x11,0x11,0x0f}, {0x11,0x11,0x11,0x1f,0x11,0x11,0x11}, {0x0e,0x04,0x04,0x04,0x04,0x04,0x0e},
    {0x07,0x02,0x02,0x02,0x02,0x12,0x0c}, {0x11,0x12,0x14,0x18,0x14,0x12,0x11}, {0x10,0x10,0x10,0x10,0x10,0x10,0x1f}, {0x11,0x1b,0x15,0x15,0x11,0x11,0x11}, {0x11,0x11,0x19,0x15,0x13,0x11,0x11}, {0x0e,0x11,0x11,0x11,0x11,0x11,0x0e},
    {0x1e,0x11,0x11,0x1e,0x10,0x10,0x10}, {0x0e,0x11,0x11,0x11,0x15,0x12,0x0d}, {0x1e,0x11,0x11,0x1e,0x14,0x12,0x11}, {0x0f,0x10,0x10,0x0e,0x01,0x01,0x1e}, {0x1f,0x04,0x04,0x04,0x04,0x04,0x04}, {0x11,0x11,0x11,0x11,0x11,0x11,0x0e},
    {0x11,0x11,0x11,0x11,0x11,0x0a,0x04}, {0x11,0x11,0x11,0x15,0x15,0x15,0x0a}, {0x11,0x11,0x0a,0x04,0x0a,0x11,0x11}, {0x11,0x11,0x0a,0x04,0x04,0x04,0x04}, {0x1f,0x01,0x02,0x04,0x08,0x10,0x1f}, {0x0e,0x08,0x08,0x08,0x08,0x08,0x0e},
    {0x00,0x10,0x08,0x04,0x02,0x01,0x00}, {0x0e,0x02,0x02,0x02,0x02,0x02,0x0e}, {0x04,0x0a,0x11,0x00,0x00,0x00,0x00}, {0x00,0x00,0x00,0x00,0x00,0x00,0x1f}, {0x08,0x04,0x00,0x00,0x00,0x00,0x00}, {0x00,0x00,0x0e,0x01,0x0f,0x11,0x0f},
    {0x10,0x10,0x16,0x19,0x11,0x11,0x1e}, {0x00,0x00,0x0e,0x10,0x10,0x11,0x0e}, {0x01,0x01,0x0d,0x13,0x11,0x11,0x0f}, {0x00,0x00,0x0e,0x11,0x1f,0x10,0x0e}, {0x06,0x09,0x08,0x1c,0x08,0x08,0x08}, {0x00,0x0f,0x11,0x11,0x0f,0x01,0x0e},
    {0x10,0x10,0x16,0x19,0x11,0x11,0x11}, {0x04,0x00,0x0c,0x04,0x04,0x04,0x0e}, {0x02,0x00,0x06,0x02,0x02,0x12,0x0c}, {0x10,0x10,0x12,0x14,0x18,0x14,0x12}, {0x0c,0x04,0x04,0x04,0x04,0x04,0x0e}, {0x00,0x00,0x1a,0x15,0x15,0x11,0x11},
    {0x00,0x00,0x16,0x19,0x11,0x11,0x11}, {0x00,0x00,0x0e,0x11,0x11,0x11,0x0e}, {0x00,0x00,0x1e,0x11,0x1e,0x10,0x10}, {0x00,0x00,0x0d,0x13,0x0f,0x01,0x01}, {0x00,0x00,0x16,0x19,0x10,0x10,0x10}, {0x00,0x00,0x0e,0x10,0x0e,0x01,0x1e},
    {0x08,0x08,0x1c,0x08,0x08,0x09,0x06}, {0x00,0x00,0x11,0x11,0x11,0x13,0x0d}, {0x00,0x00,0x11,0x11,0x11,0x0a,0x04}, {0x00,0x00,0x11,0x11,0x15,0x15,0x0a}, {0x00,0x00,0x11,0x0a,0x04,0x0a,0x11}, {0x00,0x00,0x11,0x11,0x0f,0x01,0x0e},
    {0x00,0x00,0x1f,0x02,0x04,0x08,0x1f}, {0x02,0x04,0x04,0x08,0x04,0x04,0x02}, {0x04,0x04,0x04,0x04,0x04,0x04,0x04}, {0x08,0x04,0x04,0x02,0x04,0x04,0x08}, {0x00,0x00,0x08,0x15,0x02,0x00,0x00}
};
// text in a 5x7 font, cells of 6x8 pixels times size; returns the width drawn. Bytes outside ASCII show as '?'.
int32_t fdg_window_text(unsigned char *px, int32_t w, int32_t h, int32_t x, int32_t y, const char *s, int32_t size, int32_t color) {
    if (size < 1) size = 1;
    int32_t cx = x;
    for (const unsigned char *c = (const unsigned char *)s; *c; c++) {
        if ((*c & 0xC0) == 0x80) continue; // rest of a UTF-8 character
        int g = *c >= 32 && *c < 127 ? *c - 32 : '?' - 32;
        for (int r = 0; r < 7; r++)
            for (int k = 0; k < 5; k++)
                if (fdg_window_font[g][r] >> (4 - k) & 1) fdg_window_rect(px, w, h, cx + k * size, y + r * size, size, size, color);
        cx += 6 * size;
    }
    return cx - x;
}

// ---- windows ----
/* The record of a window stays (about 100 bytes) when the window is closed, so that a closed window can still
   be asked safely, whoever has its pointer; all records are in a list. What is large, the keys, is freed. */
typedef struct fdg_window_t {
    struct fdg_window_t *next;
    void *win, *ren, *tex;
    int32_t w, h, closed, mx, my, wheel, gpu, resized;
    void *metal_view;
    uint32_t buttons, clicked;
    unsigned char *down, *pressed;  // 512 keys each in one block; fdg_window_no_keys once closed
    double last;
    const char *thread;  // fdg_window_here of the thread that opened it
} fdg_window_t;
/* SDL wants a window used only by the thread that opened it, and two threads would race for its keys. Each thread
   has its own fdg_window_here, whose address tells them apart (a new thread may get that of one that ended). */
static _Thread_local char fdg_window_here;
static void fdg_window_mine(const fdg_window_t *x) {
    if (__builtin_expect(x->thread == &fdg_window_here, 1)) return;
    fprintf(stderr, "{\"ok\":false,\"runtime_error\":{\"code\":\"FDG1008\",\"message\":\"a window belongs to the thread that opened it\"}}\n");
    exit(101);
}
static unsigned char fdg_window_no_keys[512];
static fdg_window_t *fdg_window_all;

typedef struct {
    int (*Init)(uint32_t);
    const char *(*GetError)(void);
    void *(*CreateWindow)(const char *, int, int, int, int, uint32_t);
    void *(*CreateRenderer)(void *, int, uint32_t);
    void *(*CreateTexture)(void *, uint32_t, int, int, int);
    int (*RenderSetLogicalSize)(void *, int, int);
    int (*UpdateTexture)(void *, const void *, const void *, int);
    int (*RenderClear)(void *);
    int (*RenderCopy)(void *, void *, const void *, const void *);
    void (*RenderPresent)(void *);
    int (*PollEvent)(void *);
    void (*DestroyTexture)(void *);
    void (*DestroyRenderer)(void *);
    void (*DestroyWindow)(void *);
    void (*Delay)(uint32_t);
    // optional, may be missing in old SDL2 builds: native handles and drawable size for GPU windows
    void *(*Metal_CreateView)(void *);
    void (*Metal_DestroyView)(void *);
    void *(*Metal_GetLayer)(void *);
    void (*Metal_GetDrawableSize)(void *, int *, int *);
    void (*GetWindowSizeInPixels)(void *, int *, int *);
    void (*GetWindowSize)(void *, int *, int *);
    int (*GetWindowWMInfo)(void *, void *);
    void (*GetVersion)(void *);
} fdg_window_sdl_t;
static fdg_window_sdl_t fdg_window_sdl;
static _Thread_local char fdg_window_err[300];
const char *fdg_window_error(void) { return fdg_window_err; }

static double fdg_window_now(void) {
#ifdef _WIN32
    LARGE_INTEGER f, c;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return (double)c.QuadPart / (double)f.QuadPart;
#else
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec * 1e-9;
#endif
}

static int fdg_window_load(void) {
    static int done = 0;
    if (done) return done > 0;
    const char *names[] = {
        getenv("FLEDGE_SDL2"),
#ifdef __APPLE__
        "libSDL2-2.0.0.dylib", "/opt/homebrew/lib/libSDL2-2.0.0.dylib", "/usr/local/lib/libSDL2-2.0.0.dylib",
        "/opt/homebrew/lib/libSDL2.dylib", "/usr/local/lib/libSDL2.dylib",
#elif defined(_WIN32)
        "SDL2.dll",
#else
        "libSDL2-2.0.so.0", "libSDL2.so",
#endif
    };
    void *lib = 0;
    for (size_t i = 0; i < sizeof names / sizeof *names && !lib; i++)
        if (names[i] && *names[i]) lib = dlopen(names[i], RTLD_NOW | RTLD_LOCAL);
    if (!lib) {
        strcpy(fdg_window_err, "SDL2 was not found; install it (macOS: brew install sdl2; Linux: apt install libsdl2-2.0-0; Windows: SDL2.dll on PATH) or set FLEDGE_SDL2 to its path");
        done = -1;
        return 0;
    }
    void **f = (void **)&fdg_window_sdl;
    const char *syms[] = { "SDL_Init", "SDL_GetError", "SDL_CreateWindow", "SDL_CreateRenderer", "SDL_CreateTexture",
        "SDL_RenderSetLogicalSize", "SDL_UpdateTexture", "SDL_RenderClear", "SDL_RenderCopy", "SDL_RenderPresent",
        "SDL_PollEvent", "SDL_DestroyTexture", "SDL_DestroyRenderer", "SDL_DestroyWindow", "SDL_Delay" };
    for (size_t i = 0; i < sizeof syms / sizeof *syms; i++) {
        f[i] = dlsym(lib, syms[i]);
        if (!f[i]) {
            strcpy(fdg_window_err, "SDL2 lacks ");
            strncat(fdg_window_err, syms[i], 100);
            done = -1;
            return 0;
        }
    }
    const char *opt[] = { "SDL_Metal_CreateView", "SDL_Metal_DestroyView", "SDL_Metal_GetLayer", "SDL_Metal_GetDrawableSize",
        "SDL_GetWindowSizeInPixels", "SDL_GetWindowSize", "SDL_GetWindowWMInfo", "SDL_GetVersion" };
    for (size_t i = 0; i < sizeof opt / sizeof *opt; i++) f[sizeof syms / sizeof *syms + i] = dlsym(lib, opt[i]);
    if (fdg_window_sdl.Init(0x20) != 0) { // SDL_INIT_VIDEO
        strcpy(fdg_window_err, "SDL2 cannot start video: ");
        strncat(fdg_window_err, fdg_window_sdl.GetError(), 200);
        done = -1;
        return 0;
    }
    done = 1;
    return 1;
}

// the runtime's checks of capabilities (spec/permissions.md); each stops the program when it is not allowed
void tn_cap_need(int32_t kind, const char *what);

static fdg_window_t *fdg_window_new(int32_t w, int32_t h) {
    fdg_window_t *x = calloc(1, sizeof *x);
    unsigned char *keys = calloc(2, 512);
    if (!x || !keys) { free(x); free(keys); strcpy(fdg_window_err, "out of memory"); return 0; }
    x->w = w; x->h = h; x->last = fdg_window_now();
    x->down = keys; x->pressed = keys + 512;
    x->thread = &fdg_window_here;
    return x;
}
static void fdg_window_drop(fdg_window_t *x) { free(x->down); free(x); }  // one that did not open
static fdg_window_t *fdg_window_keep(fdg_window_t *x) {
    x->next = __atomic_load_n(&fdg_window_all, __ATOMIC_RELAXED);
    while (!__atomic_compare_exchange_n(&fdg_window_all, &x->next, x, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {}
    fdg_window_err[0] = 0;
    return x;
}

// A window of w x h pixels, or an offscreen one (real false). NULL when it cannot open, see fdg_window_error.
void *fdg_window_open(const char *title, int32_t w, int32_t h, _Bool real) {
    if (w <= 0 || h <= 0) { strcpy(fdg_window_err, "width and height must be above 0"); return 0; }
    fdg_window_t *x = fdg_window_new(w, h);
    if (!x) return 0;
    if (!real) return fdg_window_keep(x);
    tn_cap_need('d', "open a window");
    if (!fdg_window_load()) { fdg_window_drop(x); return 0; }
    // centred (0x2FFF0000), shown (0x4) and resizable (0x20); the picture scales with the window
    x->win = (fdg_window_sdl.CreateWindow)(title, 0x2FFF0000, 0x2FFF0000, w, h, 0x4 | 0x20);
    if (x->win) x->ren = fdg_window_sdl.CreateRenderer(x->win, -1, 0x2 | 0x4); // accelerated, vsync
    if (x->win && !x->ren) x->ren = fdg_window_sdl.CreateRenderer(x->win, -1, 0);
    // SDL_PIXELFORMAT_ABGR8888: the bytes R, G, B, A on little-endian machines; streaming access
    if (x->ren) x->tex = fdg_window_sdl.CreateTexture(x->ren, 0x16762004, 1, w, h);
    if (!x->tex) {
        strcpy(fdg_window_err, "SDL2 cannot open a window: ");
        strncat(fdg_window_err, fdg_window_sdl.GetError(), 200);
        if (x->ren) fdg_window_sdl.DestroyRenderer(x->ren);
        if (x->win) fdg_window_sdl.DestroyWindow(x->win);
        fdg_window_drop(x);
        return 0;
    }
    fdg_window_sdl.RenderSetLogicalSize(x->ren, w, h);
    return fdg_window_keep(x);
}

// A window for a GPU API (Vulkan, Metal): no renderer of SDL, its pixels are not shown; resizable; hidden when
// asked (tests). On macOS it carries a CAMetalLayer (SDL_Metal_CreateView).
void *fdg_window_open_gpu(const char *title, int32_t w, int32_t h, _Bool hidden) {
    if (w <= 0 || h <= 0) { strcpy(fdg_window_err, "width and height must be above 0"); return 0; }
    if (!fdg_window_load()) return 0;
    fdg_window_t *x = fdg_window_new(w, h);
    if (!x) return 0;
    x->gpu = 1;
    uint32_t flags = 0x20 | (hidden ? 0x8 : 0x4); // resizable, hidden or shown
#ifdef __APPLE__
    flags |= 0x20000000; // SDL_WINDOW_METAL
    if (!fdg_window_sdl.Metal_CreateView) { strcpy(fdg_window_err, "SDL2 is older than 2.0.12: no SDL_Metal_CreateView"); fdg_window_drop(x); return 0; }
#endif
    x->win = (fdg_window_sdl.CreateWindow)(title, 0x2FFF0000, 0x2FFF0000, w, h, flags);
#ifdef __APPLE__
    if (x->win) {
        x->metal_view = fdg_window_sdl.Metal_CreateView(x->win);
        if (!x->metal_view) { fdg_window_sdl.DestroyWindow(x->win); x->win = 0; }
    }
#endif
    if (!x->win) {
        strcpy(fdg_window_err, "SDL2 cannot open a window: ");
        strncat(fdg_window_err, fdg_window_sdl.GetError(), 200);
        fdg_window_drop(x);
        return 0;
    }
    return fdg_window_keep(x);
}

// Native handles of a GPU window for a Vulkan surface. what 0: the kind, 1 "metal" (CAMetalLayer), 2 "xlib",
// 3 "wayland", 4 "win32", 0 none; what 1: the display (xlib, wayland) or HINSTANCE (win32); what 2: the layer,
// X11 Window, wl_surface or HWND.
static int64_t fdg_window_native_info(fdg_window_t *x, int32_t what) {
    if (!x) return 0;
    fdg_window_mine(x);
    if (!x->win) return 0;
#ifdef __APPLE__
    if (x->metal_view) return what == 0 ? 1 : what == 2 ? (int64_t)(intptr_t)fdg_window_sdl.Metal_GetLayer(x->metal_view) : 0;
#endif
    if (!fdg_window_sdl.GetWindowWMInfo || !fdg_window_sdl.GetVersion) return 0;
    // SDL_SysWMinfo: SDL_version (3 bytes), subsystem (int at 4), a union of pointers at 8
    union { unsigned char b[128]; int32_t i[32]; void *p[16]; } info;
    memset(&info, 0, sizeof info);
    fdg_window_sdl.GetVersion(info.b);
    if (!fdg_window_sdl.GetWindowWMInfo(x->win, &info)) return 0;
    int kind = 0;
    void *a = info.p[1], *b = info.p[2];
    switch (info.i[1]) {
    case 2: kind = 2; break;                  // SDL_SYSWM_X11: Display *, Window
    case 6: kind = 3; break;                  // SDL_SYSWM_WAYLAND: wl_display *, wl_surface *
    case 1: kind = 4; b = info.p[1]; a = info.p[3]; break; // SDL_SYSWM_WINDOWS: HWND, HDC, HINSTANCE
    }
    return what == 0 ? kind : what == 1 ? (int64_t)(intptr_t)a : what == 2 ? (int64_t)(intptr_t)b : 0;
}
int32_t fdg_window_native_kind(fdg_window_t *x) { return (int32_t)fdg_window_native_info(x, 0); }
void *fdg_window_native_ptr(fdg_window_t *x, int32_t what) { return (void *)(intptr_t)fdg_window_native_info(x, what); }

// The size of the drawable in pixels (what 0 width, 1 height): above the window size on HiDPI screens.
int32_t fdg_window_pixel_size(fdg_window_t *x, int32_t what) {
    fdg_window_mine(x);
    int w = x->w, h = x->h;
    if (x->win) {
#ifdef __APPLE__
        if (x->metal_view && fdg_window_sdl.Metal_GetDrawableSize) fdg_window_sdl.Metal_GetDrawableSize(x->win, &w, &h);
        else
#endif
        if (fdg_window_sdl.GetWindowSizeInPixels) fdg_window_sdl.GetWindowSizeInPixels(x->win, &w, &h);
        else if (fdg_window_sdl.GetWindowSize) fdg_window_sdl.GetWindowSize(x->win, &w, &h);
    }
    return what ? h : w;
}
// whether the window changed size during the last frame()
_Bool fdg_window_resized(fdg_window_t *x) { fdg_window_mine(x); return x->resized != 0; }

static int fdg_window_scancode(const char *k) {
    size_t n = strlen(k);
    if (n == 1 && k[0] >= 'a' && k[0] <= 'z') return 4 + k[0] - 'a';
    if (n == 1 && k[0] >= '1' && k[0] <= '9') return 30 + k[0] - '1';
    if (n == 1 && k[0] == '0') return 39;
    if (k[0] == 'f' && n >= 2 && n <= 3 && k[1] >= '1' && k[1] <= '9') {
        int f = atoi(k + 1);
        if (f >= 1 && f <= 12) return 57 + f;
    }
    static const struct { const char *name; int code; } t[] = {
        {"enter", 40}, {"escape", 41}, {"backspace", 42}, {"tab", 43}, {"space", 44}, {"right", 79}, {"left", 80},
        {"down", 81}, {"up", 82}, {"ctrl", 224}, {"shift", 225}, {"alt", 226}, {"right ctrl", 228},
        {"right shift", 229}, {"right alt", 230}, {"minus", 45}, {"equals", 46}, {"delete", 76}, {"home", 74},
        {"end", 77}, {"pageup", 75}, {"pagedown", 78} };
    for (size_t i = 0; i < sizeof t / sizeof *t; i++)
        if (strcmp(t[i].name, k) == 0) return t[i].code;
    return -1;
}
// whether key k is held (what 0) or went down since the last frame (what 1); "shift", "ctrl", "alt" mean either side
_Bool fdg_window_key(fdg_window_t *x, const char *k, int32_t what) {
    fdg_window_mine(x);
    int c = fdg_window_scancode(k);
    if (c < 0) return 0;
    const unsigned char *s = what ? x->pressed : x->down;
    return s[c] || (c >= 224 && c <= 226 && s[c + 4]);
}
// mouse: 0 x, 1 y, 2 wheel steps since the last frame
int32_t fdg_window_mouse(fdg_window_t *x, int32_t what) {
    fdg_window_mine(x);
    return what == 0 ? x->mx : what == 1 ? x->my : x->wheel;
}
// button 1 left, 2 middle, 3 right: held (what 0) or clicked since the last frame (what 1)
_Bool fdg_window_button(fdg_window_t *x, int32_t b, int32_t what) {
    fdg_window_mine(x);
    return b >= 1 && b <= 31 && ((what ? x->clicked : x->buttons) >> b & 1);
}

int64_t fdg_window_bytes(fdg_window_t *x) { return (int64_t)x->w * x->h * 4; }
// Shows the pixels (fdg_window_bytes of them), reads input, and waits for the next frame (vsync, or 1/60 s). False once the window is closed.
_Bool fdg_window_frame(fdg_window_t *x, const unsigned char *px) {
    fdg_window_mine(x);
    if (x->closed == 2) return 0;
    memset(x->pressed, 0, 512);
    x->clicked = 0;
    x->wheel = 0;
    x->resized = 0;
    if (x->closed) return 0;
    if (!x->win) return 1;
    if (!x->gpu) {
        fdg_window_sdl.UpdateTexture(x->tex, 0, px, x->w * 4);
        fdg_window_sdl.RenderClear(x->ren);
        fdg_window_sdl.RenderCopy(x->ren, x->tex, 0, 0);
        fdg_window_sdl.RenderPresent(x->ren);
    }
    union { uint32_t type; unsigned char b[64]; int32_t i[16]; } e; // SDL_Event, 56 bytes
    while (fdg_window_sdl.PollEvent(&e)) {
        switch (e.type) {
        case 0x100: x->closed = 1; break; // SDL_QUIT
        case 0x200:                       // SDL_WINDOWEVENT: event at byte 12; RESIZED 5, SIZE_CHANGED 6
            if (e.b[12] == 5 || e.b[12] == 6) x->resized = 1;
            break;
        case 0x300: case 0x301: {          // SDL_KEYDOWN, SDL_KEYUP: keysym.scancode at byte 16, repeat at 13
            int32_t sc = e.i[4];
            if (sc >= 0 && sc < 512) {
                if (e.type == 0x300 && !x->down[sc] && !e.b[13]) x->pressed[sc] = 1;
                x->down[sc] = e.type == 0x300;
            }
            break;
        }
        case 0x400: x->mx = e.i[5]; x->my = e.i[6]; break; // SDL_MOUSEMOTION: x, y at bytes 20, 24
        case 0x401: case 0x402: {                          // SDL_MOUSEBUTTONDOWN / UP: button at byte 16
            int b = e.b[16];
            x->mx = e.i[5]; x->my = e.i[6];
            if (b < 32) {
                if (e.type == 0x401) { x->buttons |= 1u << b; x->clicked |= 1u << b; }
                else x->buttons &= ~(1u << b);
            }
            break;
        }
        case 0x403: x->wheel += e.i[5]; break; // SDL_MOUSEWHEEL: y at byte 20
        }
    }
    // without vsync, keep to about 60 frames a second; a GPU window is paced by its presents
    if (x->gpu) { x->last = fdg_window_now(); return !x->closed; }
    double now = fdg_window_now(), wait = 1.0 / 60 - (now - x->last);
    if (wait > 0.002) fdg_window_sdl.Delay((uint32_t)(wait * 1000));
    x->last = fdg_window_now();
    return !x->closed;
}

void fdg_window_close(fdg_window_t *x) {
    if (!x) return;
    fdg_window_mine(x);
    if (x->closed == 2) return;
    if (x->win) {
        if (x->tex) fdg_window_sdl.DestroyTexture(x->tex);
        if (x->ren) fdg_window_sdl.DestroyRenderer(x->ren);
#ifdef __APPLE__
        if (x->metal_view && fdg_window_sdl.Metal_DestroyView) fdg_window_sdl.Metal_DestroyView(x->metal_view);
#endif
        fdg_window_sdl.DestroyWindow(x->win);
        x->win = 0;
    }
    free(x->down);
    x->down = x->pressed = fdg_window_no_keys;
    x->buttons = x->clicked = 0;
    x->closed = 2;
}
// For tests of input offscreen: key k goes down (1) or up (0); a button the same; and the mouse moves.
void fdg_window_feed_key(fdg_window_t *x, const char *k, _Bool down) {
    fdg_window_mine(x);
    int c = fdg_window_scancode(k);
    if (c < 0 || x->closed == 2) return;
    if (down && !x->down[c]) x->pressed[c] = 1;
    x->down[c] = down;
}
void fdg_window_feed_mouse(fdg_window_t *x, int32_t mx, int32_t my, int32_t button, _Bool down) {
    fdg_window_mine(x);
    if (x->closed == 2) return;
    x->mx = mx; x->my = my;
    if (button >= 1 && button < 32) {
        if (down) { x->buttons |= 1u << button; x->clicked |= 1u << button; }
        else x->buttons &= ~(1u << button);
    }
}
double fdg_window_time(void) { return fdg_window_now(); }
