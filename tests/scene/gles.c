// The C side of gles.fdg: EGL and OpenGL ES 3.0 opened at run time, so that building needs no headers or libraries of
// theirs. FLEDGE_GLES_DIR names a folder with libEGL and libGLESv2 in place of the system's (ANGLE on macOS).
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef unsigned int u;
typedef void *p;
#define ID(x) ((u)(uintptr_t)(x))
#define OBJ(x) ((p)(uintptr_t)(x))

#define EGL(X)                                                                                                        \
    X(p, eglGetDisplay, (p)) X(u, eglInitialize, (p, int *, int *)) X(u, eglBindAPI, (u))                              \
    X(u, eglChooseConfig, (p, const int *, p *, int, int *)) X(p, eglCreatePbufferSurface, (p, p, const int *))        \
    X(p, eglCreateContext, (p, p, p, const int *)) X(u, eglMakeCurrent, (p, p, p, p)) X(p, eglGetProcAddress, (const char *))
#define GL(X)                                                                                                         \
    X(void, glActiveTexture, (u)) X(void, glAttachShader, (u, u)) X(void, glBindBuffer, (u, u))                        \
    X(void, glBindBufferBase, (u, u, u)) X(void, glBindBufferRange, (u, u, u, intptr_t, intptr_t))                     \
    X(void, glBindFramebuffer, (u, u)) X(void, glBindSampler, (u, u)) X(void, glBindTexture, (u, u))                   \
    X(void, glBindVertexArray, (u)) X(void, glBlendFuncSeparate, (u, u, u, u))                                         \
    X(void, glBufferData, (u, intptr_t, const void *, u)) X(u, glCheckFramebufferStatus, (u)) X(void, glClear, (u))    \
    X(void, glClearColor, (float, float, float, float)) X(void, glCompileShader, (u)) X(void, glGenBuffers, (int, u *)) \
    X(void, glGenFramebuffers, (int, u *)) X(u, glCreateProgram, (void)) X(void, glGenSamplers, (int, u *))            \
    X(u, glCreateShader, (u)) X(void, glGenTextures, (int, u *)) X(void, glGenVertexArrays, (int, u *))                \
    X(void, glDepthFunc, (u)) X(void, glDepthMask, (unsigned char)) X(void, glDisable, (u))                            \
    X(void, glDrawArrays, (u, int, int)) X(void, glDrawElementsInstanced, (u, int, u, const void *, int))              \
    X(void, glEnable, (u)) X(void, glEnableVertexAttribArray, (u)) X(void, glFramebufferTexture2D, (u, u, u, u, int))  \
    X(u, glGetError, (void)) X(const char *, glGetString, (u)) X(void, glGetProgramInfoLog, (u, int, int *, char *)) X(void, glGetProgramiv, (u, u, int *))   \
    X(void, glGetShaderInfoLog, (u, int, int *, char *)) X(u, glGetUniformBlockIndex, (u, const char *))               \
    X(int, glGetUniformLocation, (u, const char *)) X(void, glLinkProgram, (u))                                        \
    X(void, glReadPixels, (int, int, int, int, u, u, void *)) X(void, glSamplerParameteri, (u, u, int))                \
    X(void, glShaderSource, (u, int, const char *const *, const int *)) X(void, glTexStorage2D, (u, int, u, int, int)) \
    X(void, glTexSubImage2D, (u, int, int, int, int, int, u, u, const void *)) X(void, glUniform1i, (int, int))        \
    X(void, glUniformBlockBinding, (u, u, u)) X(void, glUseProgram, (u))                                               \
    X(void, glVertexAttribPointer, (u, int, u, unsigned char, int, const void *)) X(void, glViewport, (int, int, int, int))
#define DECLARE(ret, name, args) static ret(*name) args;
EGL(DECLARE)
GL(DECLARE)

static char msg[4096];

static p library(const char *name) {
    const char *dir = getenv("FLEDGE_GLES_DIR");
    char path[2048];
#ifdef __APPLE__
    const char *end = "dylib";
#else
    const char *end = "so";
#endif
    snprintf(path, sizeof path, "%s%s%s.%s", dir ? dir : "", dir ? "/" : "", name, end);
    return dlopen(path, RTLD_NOW | RTLD_GLOBAL);
}

// "" or what is missing
const char *fdg_es_open(void) {
    p egl = library("libEGL"), gles = library("libGLESv2");
    if (!egl || !gles) {
        const char *e = dlerror();
        snprintf(msg, sizeof msg, "no EGL or OpenGL ES library: %s", e ? e : "");
        return msg;
    }
#define LOAD(ret, name, args) if (!(*(p *)&name = dlsym(egl, #name))) return "no " #name;
    EGL(LOAD)
#undef LOAD
#define LOAD(ret, name, args) if (!(*(p *)&name = dlsym(gles, #name)) && !(*(p *)&name = eglGetProcAddress(#name))) return "no " #name;
    GL(LOAD)
    p d = eglGetDisplay(0), config, surface, context;
    int n = 0;
    if (!d || !eglInitialize(d, 0, 0)) return "no EGL display";
    eglBindAPI(0x30A0); // EGL_OPENGL_ES_API
    // EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_NONE
    if (!eglChooseConfig(d, (int[]){0x3033, 1, 0x3040, 0x40, 0x3038}, &config, 1, &n) || !n) return "no EGL config for OpenGL ES 3";
    surface = eglCreatePbufferSurface(d, config, (int[]){0x3057, 16, 0x3056, 16, 0x3038}); // EGL_WIDTH, EGL_HEIGHT
    context = eglCreateContext(d, config, 0, (int[]){0x3098, 3, 0x3038}); // EGL_CONTEXT_CLIENT_VERSION
    if (!surface || !context || !eglMakeCurrent(d, surface, surface, context)) return "no OpenGL ES 3 context";
    return "";
}
const char *fdg_es_renderer(void) {
    snprintf(msg, sizeof msg, "%s, %s", glGetString(0x1F01), glGetString(0x1F02)); // GL_RENDERER, GL_VERSION
    return msg;
}

#define MAKE(name, gen) p fdg_es_create_##name(p gl) { u x = 0; gen(1, &x); return OBJ(x); }
MAKE(buffer, glGenBuffers)
MAKE(framebuffer, glGenFramebuffers)
MAKE(sampler, glGenSamplers)
MAKE(texture, glGenTextures)
MAKE(vertex_array, glGenVertexArrays)
p fdg_es_create_program(p gl) { return OBJ(glCreateProgram()); }
p fdg_es_create_shader(p gl, int type) { return OBJ(glCreateShader(type)); }

void fdg_es_active_texture(p gl, int t) { glActiveTexture(t); }
void fdg_es_attach_shader(p gl, p prog, p s) { glAttachShader(ID(prog), ID(s)); }
void fdg_es_bind_buffer(p gl, int t, p b) { glBindBuffer(t, ID(b)); }
void fdg_es_bind_buffer_base(p gl, int t, int i, p b) { glBindBufferBase(t, i, ID(b)); }
void fdg_es_bind_buffer_range(p gl, int t, int i, p b, int64_t at, int64_t n) { glBindBufferRange(t, i, ID(b), at, n); }
void fdg_es_bind_framebuffer(p gl, int t, p f) { glBindFramebuffer(t, ID(f)); }
void fdg_es_bind_sampler(p gl, int i, p s) { glBindSampler(i, ID(s)); }
void fdg_es_bind_texture(p gl, int t, p x) { glBindTexture(t, ID(x)); }
void fdg_es_bind_vertex_array(p gl, p a) { glBindVertexArray(ID(a)); }
void fdg_es_blend_func_separate(p gl, int a, int b, int c, int d) { glBlendFuncSeparate(a, b, c, d); }
void fdg_es_buffer_data(int t, int64_t n, const void *data, int how) { glBufferData(t, n, data, how); }
int fdg_es_check_framebuffer_status(p gl, int t) { return glCheckFramebufferStatus(t); }
void fdg_es_clear(p gl, int mask) { glClear(mask); }
void fdg_es_clear_color(p gl, double r, double g, double b, double a) { glClearColor(r, g, b, a); }
void fdg_es_compile_shader(p gl, p s) { glCompileShader(ID(s)); }
void fdg_es_depth_func(p gl, int f) { glDepthFunc(f); }
void fdg_es_depth_mask(p gl, bool on) { glDepthMask(on); }
void fdg_es_disable(p gl, int x) { glDisable(x); }
void fdg_es_draw_arrays(p gl, int mode, int first, int n) { glDrawArrays(mode, first, n); }
void fdg_es_draw_elements_instanced(p gl, int mode, int n, int type, int64_t at, int instances) { glDrawElementsInstanced(mode, n, type, OBJ(at), instances); }
void fdg_es_enable(p gl, int x) { glEnable(x); }
void fdg_es_enable_vertex_attrib_array(p gl, int i) { glEnableVertexAttribArray(i); }
void fdg_es_framebuffer_texture_2d(p gl, int t, int at, int kind, p x, int level) { glFramebufferTexture2D(t, at, kind, ID(x), level); }
int fdg_es_get_error(p gl) { return glGetError(); }
const char *fdg_es_get_program_info_log(p gl, p prog) { msg[0] = 0; glGetProgramInfoLog(ID(prog), sizeof msg, 0, msg); return msg; }
p fdg_es_get_program_parameter(p gl, p prog, int name) { int v = 0; glGetProgramiv(ID(prog), name, &v); return OBJ((intptr_t)v); }
bool fdg_es_to_bool(p v) { return v != 0; }
const char *fdg_es_get_shader_info_log(p gl, p s) { msg[0] = 0; glGetShaderInfoLog(ID(s), sizeof msg, 0, msg); return msg; }
int fdg_es_get_uniform_block_index(p gl, p prog, const char *name) { return glGetUniformBlockIndex(ID(prog), name); }
p fdg_es_get_uniform_location(p gl, p prog, const char *name) { return OBJ((intptr_t)glGetUniformLocation(ID(prog), name)); }
void fdg_es_link_program(p gl, p prog) { glLinkProgram(ID(prog)); }
void fdg_es_read_pixels(p gl, int x, int y, int w, int h, int format, int type, void *to) { glReadPixels(x, y, w, h, format, type, to); }
void fdg_es_sampler_parameteri(p gl, p s, int name, int v) { glSamplerParameteri(ID(s), name, v); }
void fdg_es_shader_source(p gl, p s, const char *src) { glShaderSource(ID(s), 1, &src, 0); }
void fdg_es_tex_storage_2d(p gl, int t, int levels, int format, int w, int h) { glTexStorage2D(t, levels, format, w, h); }
void fdg_es_tex_sub_image_2d(p gl, int t, int level, int x, int y, int w, int h, int format, int type, const void *px) { glTexSubImage2D(t, level, x, y, w, h, format, type, px); }
void fdg_es_uniform1i(p gl, p at, int x) { glUniform1i((int)(intptr_t)at, x); }
void fdg_es_uniform_block_binding(p gl, p prog, int i, int at) { glUniformBlockBinding(ID(prog), i, at); }
void fdg_es_use_program(p gl, p prog) { glUseProgram(ID(prog)); }
void fdg_es_vertex_attrib_pointer(p gl, int i, int n, int type, bool norm, int stride, int64_t at) { glVertexAttribPointer(i, n, type, norm, stride, OBJ(at)); }
void fdg_es_viewport(p gl, int x, int y, int w, int h) { glViewport(x, y, w, h); }

void fdg_es_image(int f, int w, int h) {
    void (*im)(u, int, int, int, int, int, u, u, const void *) = eglGetProcAddress("glTexImage2D");
    im(0x0DE1, 0, f, w, h, 0, f == 35898 ? 0x1907 : 0x1908, f == 32856 ? 0x1401 : f == 34842 ? 0x140B : 0x1406, 0);
}
void fdg_es_parameter(int n, int v) {
    void (*pa)(u, u, int) = eglGetProcAddress("glTexParameteri");
    pa(0x0DE1, n, v);
}
const char *fdg_es_floats(void) {
    float v[4] = {7, 7, 7, 7};
    u e0 = glGetError();
    glReadPixels(0, 0, 1, 1, 0x1908, 0x1406, v);
    snprintf(msg, sizeof msg, "%g %g %g %g (errors %x %x)", v[0], v[1], v[2], v[3], e0, glGetError());
    return msg;
}
const char *fdg_es_extensions(void) { return glGetString(0x1F03); }
