// An independent C++11 provider. Compile it before generating the adapter.
// No generated declarations, shared object layout or runtime headers.
#include <cstdint>
#include <cstddef>
#include <new>

struct Counter {
    std::int32_t calls;
    Counter() : calls(0) {}
};

extern "C" {
static void *create() { return new(std::nothrow) Counter; }
static void destroy(void *p) { delete static_cast<Counter *>(p); }
static std::int32_t apply(void *p, std::int64_t x, std::int64_t *out) {
    Counter &state = *static_cast<Counter *>(p);
    if (state.calls == INT32_MAX) return 0;
    ++state.calls;
    *out = x;
    return 1;
}
static std::int32_t score(void *, double x, std::int32_t n, double *out) {
    *out = x - n;
    return 1;
}
static std::int32_t count(void *p, std::int32_t *out) {
    *out = static_cast<Counter *>(p)->calls;
    return 1;
}

struct Table {
    std::uint32_t version, size;
    const char *signature;
    void *(*make)();
    void (*drop)(void *);
    std::int32_t (*apply)(void *, std::int64_t, std::int64_t *);
    std::int32_t (*score)(void *, double, std::int32_t, double *);
    std::int32_t (*count)(void *, std::int32_t *);
};
static_assert(sizeof(Table) == 56 && alignof(Table) == 8, "v1 table");
static_assert(offsetof(Table, signature) == 8 && offsetof(Table, make) == 16 &&
              offsetof(Table, apply) == 32 && offsetof(Table, count) == 48, "v1 offsets");

#ifdef _WIN32
__declspec(dllexport)
#else
__attribute__((visibility("default")))
#endif
const Table *fdg_plugin_query() {
    static const Table t = {
        1, sizeof(Table),
        "Transform:apply(Self,long)->long!;score(Self,f64,int)->f64!;count(Self)->int!;",
        create, destroy, apply, score, count
    };
    return &t;
}
}
