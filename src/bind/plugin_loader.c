
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
typedef HMODULE Library;
static int absolute(const char *s) {
    return ((s[0] >= 'A' && s[0] <= 'Z') || (s[0] >= 'a' && s[0] <= 'z')) &&
        s[1] == ':' && (s[2] == '/' || s[2] == '\\');
}
static Library load(const char *path) {
    int len = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (!len) return NULL;
    wchar_t *wide = malloc(sizeof(wchar_t) * (size_t)len);
    if (!wide) return NULL;
    Library lib = NULL;
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, len)) {
        for (int i = 0; i < len; ++i)
            if (wide[i] == L'/') wide[i] = L'\\';
        lib = LoadLibraryExW(wide, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    free(wide);
    return lib;
}
static int unload(Library lib) { return FreeLibrary(lib) != 0; }
#define QUERY(lib) ((Query)(void *)GetProcAddress(lib, "fdg_plugin_query"))
#else
#include <dlfcn.h>
typedef void *Library;
static int absolute(const char *s) { return s[0] == '/'; }
static Library load(const char *path) { return dlopen(path, RTLD_NOW | RTLD_LOCAL); }
static int unload(Library lib) { return dlclose(lib) == 0; }
#define QUERY(lib) ((Query)dlsym(lib, "fdg_plugin_query"))
#endif

typedef const FdgPlugin *(*Query)(void);
typedef struct Instance {
    Library lib;
    FdgPlugin table;
    void *object, *id;
    int busy;
    struct Instance *next;
} Instance;

// A value copy shares its owner's token. Never expose or dereference a stale
// allocation address, even when a new instance reuses an old allocation.
static _Thread_local Instance *live;
static uintptr_t next_id = 1;
static void *new_id(void) {
    uintptr_t id = __atomic_load_n(&next_id, __ATOMIC_RELAXED);
    while (id != UINTPTR_MAX) {
        if (__atomic_compare_exchange_n(&next_id, &id, id + 1, 0, __ATOMIC_RELAXED, __ATOMIC_RELAXED))
            return (void *)id;
    }
    return NULL;
}

static Instance *lookup(void *id) {
    for (Instance *p = live; p; p = p->next)
        if (p->id == id) return p;
    return NULL;
}

enum {
    FDGP_CLOSED = 1, FDGP_BUSY, FDGP_INVALID, FDGP_CALL_FAILED, FDGP_LOAD_FAILED, FDGP_NO_QUERY, FDGP_WRONG_VERSION, FDGP_WRONG_SIZE,
    FDGP_WRONG_SIGNATURE, FDGP_MISSING_METHOD, FDGP_CREATE_FAILED, FDGP_NO_MEMORY, FDGP_UNLOAD_FAILED
};

const char *@PREFIX@_error(int32_t status) {
    switch (status) {
    case FDGP_CLOSED: return "plugin closed or not on owner thread";
    case FDGP_BUSY: return "plugin busy";
    case FDGP_INVALID: return "expected an absolute plugin path and a valid output buffer";
    case FDGP_CALL_FAILED: return "plugin method failed";
    case FDGP_LOAD_FAILED: return "cannot load plugin";
    case FDGP_NO_QUERY: return "missing fdg_plugin_query";
    case FDGP_WRONG_VERSION: return "incompatible plugin version";
    case FDGP_WRONG_SIZE: return "incompatible plugin table size";
    case FDGP_WRONG_SIGNATURE: return "incompatible plugin signature";
    case FDGP_MISSING_METHOD: return "missing plugin method";
    case FDGP_CREATE_FAILED: return "cannot create plugin object";
    case FDGP_NO_MEMORY: return "cannot allocate plugin handle";
    case FDGP_UNLOAD_FAILED: return "cannot unload plugin";
    default: return "unknown plugin error";
    }
}

int32_t @PREFIX@_open(const char *path, int64_t n, void **out, int64_t room) {
    if (!path || n <= 0 || (uint64_t)n != strlen(path) || !absolute(path) || !out || room != 1)
        return FDGP_INVALID;
    Library lib = load(path);
    if (!lib) return FDGP_LOAD_FAILED;
    Query query = QUERY(lib);
    const FdgPlugin *table = query ? query() : NULL;
    int status = 0;
    if (!query) status = FDGP_NO_QUERY;
    else if (!table || table->version != FDG_PLUGIN_ABI) status = FDGP_WRONG_VERSION;
    else if (table->size != sizeof(FdgPlugin)) status = FDGP_WRONG_SIZE;
    else if (!table->signature || strcmp(table->signature, FDG_PLUGIN_SIGNATURE)) status = FDGP_WRONG_SIGNATURE;
    else if (!table->create || !table->destroy@CHECK@) status = FDGP_MISSING_METHOD;
    if (status) {
        unload(lib);
        return status;
    }
    Instance *p = calloc(1, sizeof(*p));
    if (!p || !(p->id = new_id())) {
        free(p);
        unload(lib);
        return FDGP_NO_MEMORY;
    }
    p->lib = lib;
    p->table = *table;
    p->object = p->table.create();
    if (!p->object) {
        free(p);
        unload(lib);
        return FDGP_CREATE_FAILED;
    }
    p->next = live;
    live = p;
    *out = p->id;
    return 0;
}

int32_t @PREFIX@_close(void *id) {
    Instance **slot = &live;
    while (*slot && (*slot)->id != id) slot = &(*slot)->next;
    Instance *p = *slot;
    if (!p) return FDGP_CLOSED;
    if (p->busy) return FDGP_BUSY;
    *slot = p->next;
    p->table.destroy(p->object);
    int ok = unload(p->lib);
    free(p);
    return ok ? 0 : FDGP_UNLOAD_FAILED;
}
