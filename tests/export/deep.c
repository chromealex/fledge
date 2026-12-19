// Recursion without end in a library (deep.fdg) is FDG1009 for that call; the host goes on, and the next call works.
// Usage: deep [--asan | --tsan]: without the fibers, as these two don't know a switch of stacks
#ifndef _WIN32
#define _XOPEN_SOURCE 700
#define _DARWIN_C_SOURCE
#define _GNU_SOURCE
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "deep.h"
#ifdef _WIN32
#include <windows.h>
#include <psapi.h>
#else
#include <pthread.h>
#include <sys/resource.h>
#include <ucontext.h>
#endif

enum { NO_END = 2000000000, MANY = 3000000 };
#ifdef ROOMS
unsigned rooms(void);
#else
static unsigned rooms(void) { return 0; }
#endif
static int bad;
static int64_t room; // ThreadSanitizer keeps at most 65536 nested calls, so with it a thread uses 1 MB of its stack
static void check(const char *what, int ok) {
    if (!ok) { printf("FAIL %s: %s\n", what, deep_error() ? deep_error() : "no error"); bad = 1; }
}
static int too_deep(void) { return deep_error() && strstr(deep_error(), "\"code\":\"FDG1009\"") != 0; }
static void works(const char *what) {
    fl_str r = ready();
    check(what, !deep_error() && r.ptr && !strcmp(r.ptr, "ready") && down(100) == 297 && !deep_error());
}

// host -> Fledge -> host -> Fledge ...
static __thread int levels, caught;
static int32_t again(void *ctx, int32_t n) {
    levels++;
    if (n == 0) return 0;
    int32_t r = bounce(n - 1, (fl_fn_int__int){ again, ctx });
    if (deep_error()) caught++;
    return r;
}

static void all(const char *where, int deep_ok) {
    char name[100];
#define TOO_DEEP(call) do { (void)(call); snprintf(name, sizeof name, "%s: %s", where, #call); check(name, too_deep()); works(name); } while (0)
    TOO_DEEP(down(NO_END));
    TOO_DEEP(down(NO_END)); // the second time too
    TOO_DEEP(even(NO_END));
    TOO_DEEP(keeps(MANY));
    TOO_DEEP(maps(NO_END));
    TOO_DEEP(copies(MANY));
    TOO_DEEP(freezes(MANY));
    if (!room) {
        TOO_DEEP(task(NO_END));
        TOO_DEEP(loops(NO_END));
    } else { // these run on threads of Fledge, whose stacks the host does not set
        task(5000); check(where, !deep_error());
        loops(5000); check(where, !deep_error());
    }
    TOO_DEEP(locked(NO_END));
    levels = caught = 0;
    again(0, NO_END);
    snprintf(name, sizeof name, "%s: through the host", where);
    check(name, caught > 0 && levels > 100);
    works(name);
    // what fits still works
    check(where, down(deep_ok) >= 0 && !deep_error());
}

// a thread of the host that ends soon
static void brief(void) {
    deep_set_stack(room);
    down(NO_END);
    check("a short thread", too_deep());
    works("a short thread");
    deep_thread_end();
}

#ifdef _WIN32
static DWORD WINAPI small(LPVOID x) { all("small thread", 1000); deep_thread_end(); (void)x; return 0; }
static DWORD WINAPI one_of_many(LPVOID x) {
    for (int i = 0; i < 50; i++) { down(NO_END); check("one of many threads", too_deep()); works("one of many threads"); }
    deep_thread_end(); (void)x; return 0;
}
static void run(LPTHREAD_START_ROUTINE f, int n, size_t stack) {
    HANDLE t[8];
    for (int i = 0; i < n; i++) t[i] = CreateThread(0, stack, f, 0, STACK_SIZE_PARAM_IS_A_RESERVATION, 0);
    for (int i = 0; i < n; i++) { WaitForSingleObject(t[i], INFINITE); CloseHandle(t[i]); }
}
static long long memory(void) { // KB
    PROCESS_MEMORY_COUNTERS m;
    return GetProcessMemoryInfo(GetCurrentProcess(), &m, sizeof m) ? (long long)m.PagefileUsage / 1024 : 0;
}
static __thread LPVOID home;
static VOID CALLBACK fiber(LPVOID x) { all("fiber", 100); (void)x; SwitchToFiber(home); }
static void fibers(void) {
    home = ConvertThreadToFiber(0);
    LPVOID f = CreateFiberEx(65536, 512 << 10, 0, fiber, 0);
    SwitchToFiber(f);
    DeleteFiber(f);
    ConvertFiberToThread();
}
static DWORD WINAPI short_lived(LPVOID x) { brief(); (void)x; return 0; }
static DWORD WINAPI with_fibers(LPVOID x) { for (int i = 0; i < 5; i++) fibers(); deep_thread_end(); (void)x; return 0; }
#else
static void *small(void *x) { all("small thread", 1000); deep_thread_end(); return x; }
static void *one_of_many(void *x) {
    for (int i = 0; i < 50; i++) { down(NO_END); check("one of many threads", too_deep()); works("one of many threads"); }
    deep_thread_end(); return x;
}
static void run(void *(*f)(void *), int n, size_t stack) {
    pthread_t t[8];
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setstacksize(&a, stack);
    for (int i = 0; i < n; i++) if (pthread_create(&t[i], &a, f, 0)) { printf("FAIL no thread\n"); exit(1); }
    for (int i = 0; i < n; i++) pthread_join(t[i], 0);
}
static long long memory(void) { // KB, the highest so far
    struct rusage u;
    getrusage(RUSAGE_SELF, &u);
#ifdef __APPLE__
    return u.ru_maxrss / 1024;
#else
    return u.ru_maxrss;
#endif
}
static __thread ucontext_t home, other;
static void fiber(void) { all("fiber", 100); }
static void fiber_sized(void) { deep_set_stack(900 << 10); all("fiber with its size", 10000); deep_set_stack(0); }
static void on_fiber(void (*f)(void), size_t size) {
    char *stack = malloc(size);
    getcontext(&other);
    other.uc_stack.ss_sp = stack;
    other.uc_stack.ss_size = size;
    other.uc_link = &home;
    makecontext(&other, f, 0);
    swapcontext(&home, &other);
    free(stack);
}
static void fibers(void) { on_fiber(fiber, 256 << 10); on_fiber(fiber_sized, 1 << 20); }
static void *short_lived(void *x) { brief(); return x; }
static void *with_fibers(void *x) { for (int i = 0; i < 5; i++) fibers(); deep_thread_end(); return x; }
#endif

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "--tsan")) room = 1 << 20;
    deep_set_stack(room);
    all("main thread", 30000);
    run(small, 1, 256 << 10);
    run(one_of_many, 8, 1 << 20);
    // threads start and end all the time, with stacks of many sizes, and leave no place counted in the table of stacks
    // (the threads that `parallel` keeps stay in it)
    unsigned before_them = rooms();
    for (int i = 0; i < 40; i++) run(short_lived, 8, (size_t)(256 + i * 64) << 10);
    works("after many threads");
    if (rooms() != before_them) { printf("FAIL %u places of stacks were counted, then %u\n", before_them, rooms()); bad = 1; }
    if (argc < 2 || (strcmp(argv[1], "--asan") && strcmp(argv[1], "--tsan"))) {
        fibers();
        works("after the fibers");
        run(with_fibers, 8, 1 << 20);
        works("after fibers on many threads");
    }
    // what the host allows, below what the thread has
    deep_set_stack(200 << 10);
    down(NO_END);
    check("set_stack", too_deep());
    deep_set_stack(room);
    works("set_stack");
    for (int i = 0; i < 20; i++) keeps(MANY);
    long long before = memory();
    for (int i = 0; i < 300; i++) keeps(MANY);
    long long after = memory();
    if (after > before + before / 4 + 4096) { printf("FAIL memory grows with each ended call: %lld KB, then %lld KB\n", before, after); bad = 1; }
    deep_thread_end();
    printf(bad ? "bad\n" : "ok\n");
    return bad;
}
