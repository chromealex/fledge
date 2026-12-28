// The shader compiler at run time (tests/embed_shader.sh): fledge_shader of fledge.h. Prints what the test compares.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "fledge.h"
#ifndef __wasm__
#include <pthread.h>
#endif

static const char *graph =
    "use common\n"
    "use lib/noise as n\n"
    "\n"
    "struct Frame {\n"
    "\ttint: vec4\n"
    "}\n"
    "\n"
    "const HDR = feature(\"hdr\")\n"
    "\n"
    "@fragment\n"
    "fn shade(@location(0) uv: vec2, frame: Frame, t: texture2d, s: sampler) -> vec4 {\n"
    "\tvar c = common.twice(sample(t, s, uv))*frame.tint*n.wave(uv.x)\n"
    "\tif HDR {\n"
    "\t\tc *= 4.0\n"
    "\t}\n"
    "\treturn c\n"
    "}\n"
    "\n"
    "@compute(8, 8, 1)\n"
    "fn clear(@builtin(global_invocation_id) id: uvec3, out: [float]) {\n"
    "\tout[int(id.x)] = 0.0\n"
    "}\n";
static const fledge_shader_file files[] = {
    {"common", "fn twice(c: vec4) -> vec4 {\n\treturn c*2.0\n}\n"},
    {"lib/noise.fdg", "fn wave(x: float) -> float {\n\treturn sin(x)\n}\n"},
};

static fledge_shader_options opts(const char *target, const char *entry) {
    fledge_shader_options o;
    memset(&o, 0, sizeof o);
    o.target = target;
    o.entry = entry;
    o.files = files;
    o.file_count = 2;
    return o;
}
static void fails(const char *what, const char *source, fledge_shader_options o) {
    char *e = 0;
    size_t n = 7;
    void *p = fledge_shader(source, &o, &n, &e);
    printf("%s: %s %d %s\n", what, p ? "compiled" : "no code", (int)n, e ? e : "no error");
    fledge_shader_free(p);
    fledge_shader_free(e);
}

#ifndef __wasm__
typedef struct {
    int at, bad;
    char *want;
} worker;
static void *work(void *user) {
    worker *w = user;
    // half of the threads compile with the feature: a call must not see the features of another
    for (int i = 0; i < 20; i++) {
        fledge_shader_options o = opts("msl", "shade");
        o.features = w->at%2 ? "other, hdr" : 0;
        char *p = fledge_shader(graph, &o, 0, 0);
        w->bad += !p || strcmp(p, w->want) != 0;
        fledge_shader_free(p);
    }
    return 0;
}
#endif

int main(int argc, char **argv) {
    static const char *targets[] = {"msl", "spirv", "wgsl", "hlsl", "webgl2", "hlsl50", "resources"};
    for (int i = 0; i < 7; i++) {
        fledge_shader_options o = opts(i == 6 ? "msl" : targets[i], "shade");
        o.resources = i == 6;
        size_t n = 0;
        char *e = 0, path[1000];
        char *p = fledge_shader(graph, &o, &n, &e);
        if (!p) return printf("%s: %s\n", targets[i], e), 1;
        if (p[n] != 0 || (uintptr_t)p%16) return printf("%s: no zero byte or not aligned\n", targets[i]), 1;
        snprintf(path, sizeof path, "%s/lib.%s", argc > 1 ? argv[1] : ".", targets[i]);
        FILE *f = fopen(path, "wb");
        if (!f || fwrite(p, 1, n, f) != n || fclose(f)) return printf("cannot write %s\n", path), 1;
        fledge_shader_free(p);
    }

    fails("an error in the shader", "@fragment\nfn f() -> vec4 {\n\treturn 1\n}\n", opts("msl", 0));
    fledge_shader_file bad[] = {{"common", "// one line\nfn twice(c: vec4) -> vec4 {\n\treturn d\n}\n"}, files[1]};
    fledge_shader_options o = opts("msl", 0);
    o.files = bad;
    o.name = "water.fdg";
    fails("an error in another file", graph, o);
    fails("a file that was not given", "use comon\n@fragment\nfn f() -> vec4 {\n\treturn vec4(1.0)\n}\n", opts("msl", 0));
    fails("a file on disk", "use shader_on_disk\n@fragment\nfn f() -> vec4 {\n\treturn vec4(1.0)\n}\n", opts("msl", 0));
    fails("no such entry", graph, opts("msl", "nothing"));
    fails("what the target lacks", graph, opts("webgl2", "clear"));
    fails("no such target", graph, opts("cg", 0));
    fails("no target", graph, opts(0, 0));
    fails("no source", 0, opts("msl", 0));
    fails("not UTF-8", "fn f() \xff\n", opts("msl", 0));

    // texts that no program is: an error, never a crash
    char *deep = malloc(400001);
    memset(deep, '(', 400000);
    deep[400000] = 0;
    fledge_shader_options m = opts("spirv", 0);
    char *e = 0;
    if (fledge_shader(deep, &m, 0, &e) || !e) return printf("400000 open parentheses compiled\n"), 1;
    fledge_shader_free(e);
    size_t len = strlen(graph);
    for (size_t cut = 0; cut < len; cut += 3) {
        memcpy(deep, graph, cut);
        strcpy(deep + cut, graph + cut + 1); // without one character
        e = 0;
        void *p = fledge_shader(deep, &m, 0, &e);
        if (!p == !e || (e && strstr(e, "please report"))) return printf("without character %d: %s\n", (int)cut, e ? e : "neither code nor error"), 1;
        fledge_shader_free(p);
        fledge_shader_free(e);
    }
    free(deep);

    char *want[2];
    for (int i = 0; i < 2; i++) {
        fledge_shader_options a = opts("msl", "shade");
        a.features = i ? "hdr" : 0;
        want[i] = fledge_shader(graph, &a, 0, 0);
    }
    if (!want[0] || !want[1] || !strcmp(want[0], want[1])) return printf("the feature changes nothing\n"), 1;
    int wrong = 0;
#ifndef __wasm__ // which has one thread
    worker w[6];
    pthread_t t[6];
    for (int i = 0; i < 6; i++) {
        w[i] = (worker){i, 0, want[i%2]};
        if (pthread_create(&t[i], 0, work, &w[i])) return printf("no thread\n"), 1;
    }
    for (int i = 0; i < 6; i++) {
        pthread_join(t[i], 0);
        wrong += w[i].bad;
    }
#endif
    fledge_shader_free(want[0]);
    fledge_shader_free(want[1]);
    printf("wrong results on 6 threads: %d\n", wrong);
    return 0;
}
