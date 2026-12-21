/* Look at the runtime of the linked host, not the process RSS. A host thread
 * can end immediately after a call. It must not strand a private spare list. */
#include "../../src/runtime.c"
#include "fledge.h"
#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "worker_memory:%d: %s\n", __LINE__, #expr); exit(1); } } while (0)

#ifdef _WIN32
typedef HANDLE worker;
#define ENTRY(name) static DWORD WINAPI name(LPVOID arg)
#define START(t, f, a) CHECK((t = CreateThread(NULL, 0, f, a, 0, NULL)) != NULL)
static void join_worker(worker t) {
    CHECK(WaitForSingleObject(t, INFINITE) == WAIT_OBJECT_0);
    CHECK(CloseHandle(t));
}
#else
typedef pthread_t worker;
#define ENTRY(name) static void *name(void *arg)
#define START(t, f, a) CHECK(!pthread_create(&(t), NULL, f, a))
static void join_worker(worker t) { CHECK(!pthread_join(t, NULL)); }
#endif

static fledge_program *p;
// The outer call has no views. The two inner calls each borrow one array.
static const char source[] =
"fn small(data: [int]) -> int {\n\tif data[0] == 10000 {\n\t\tpause_here()\n\t}\n\treturn data[0] + 1\n}\n"
"fn outer(n: int) -> int {\n\tlet a = inside(n)\n\treturn inside(a)\n}\n";

static fledge_value inside(void *user, const fledge_value *args, int32_t n) {
    (void)user;
    CHECK(n == 1);
    int32_t data[] = { (int32_t)args[0].i };
    fledge_value a = fledge_array(data, 1), out = fledge_none();
    char *err = 0;
    CHECK(!fledge_call(p, "small", &a, 1, &out, &err));
    CHECK(!err && out.i == data[0] + 1);
    CHECK(tn_views && tn_capviews && !tn_nviews); // still inside the outer call
    return out;
}

ENTRY(work) {
    int jobs = *(int *)arg;
    for (int i = 0; i < jobs; ++i) {
        fledge_value input = fledge_int(i), out = fledge_none();
        char *err = 0;
        CHECK(!fledge_call(p, "outer", &input, 1, &out, &err));
        CHECK(out.i == i + 2 && !err);
        CHECK(!tn_spare && !tn_views && !tn_now_chunk && !tn_nviews && !tn_capviews);
    }
    return 0;
}

static fledge_value pause_here(void *user, const fledge_value *args, int32_t n) {
    (void)user; (void)args;
    CHECK(!n);
    fledge_yield(fledge_int(17));
    return fledge_none();
}

static fledge_co *co;
ENTRY(step) {
    int first = *(int *)arg;
    fledge_value out = fledge_none();
    char *err = 0;
    int status = fledge_co_resume(co, fledge_none(), &out, &err);
    CHECK(!err && status == (first ? 2 : 0) && out.i == (first ? 17 : 10002));
    int once = 1;
    return work(&once);
}

int main(void) {
    fledge_context *c = fledge_context_new();
    CHECK(!fledge_context_host(c, "fn inside(n: int) -> int", inside, NULL));
    CHECK(!fledge_context_host(c, "fn pause_here()", pause_here, NULL));
    char *err = 0;
    p = fledge_context_compile(c, source, &err);
    if (!p) { fprintf(stderr, "%s\n", err); return 2; }
    fledge_context_free(c);
    int once = 1, many = 128;
    worker ts[6];
    for (int i = 0; i < 24; i++) {
        START(ts[0], work, &once);
        join_worker(ts[0]);
    }
    for (int i = 0; i < 6; i++) START(ts[i], work, &many);
    for (int i = 0; i < 6; i++) join_worker(ts[i]);
    CHECK(tn_embed_chunk && !tn_embed_chunk->before && tn_embed_views);
    CHECK(tn_embed_chunk->end - (char *)tn_embed_chunk == (1 << 20));
    // A reentrant call with a host array waits on one thread and finishes on another.
    fledge_value input = fledge_int(10000);
    co = fledge_co_new(p, "outer", &input, 1, &err);
    CHECK(co && !err);
    for (int first_step = 1; first_step >= 0; first_step--) {
        START(ts[0], step, &first_step);
        join_worker(ts[0]);
    }
    fledge_co_free(co);
    fledge_free(p);
    CHECK(!tn_embed_chunk && !tn_embed_views);
    return 0;
}
