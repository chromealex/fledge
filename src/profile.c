// The sampling part of `fledge profile` and of fledge_set_profiling (src/profile.rs, spec/profile.md). A thread of
// its own looks at the threads of the program up to 1000 times a second: for each one that used processor time
// since the last look it reads the stack. Nothing is added to the interpreter or to machine code for this.
// macOS and Windows: the thread is suspended while its stack is read. Linux: a signal makes it read its own.
// While a thread is suspended it may hold any lock, so nothing here allocates or prints then.
// This file is part of the compiler and of libfledge, not of the programs that `fledge build` makes.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#define _DARWIN_C_SOURCE
#include <stdint.h>
#include <stddef.h>
#include <string.h>

#define MAX 1024 // frames of a sample that are kept: the innermost ones
typedef uint64_t u64;

// ---- what profile.rs tells about machine code: functions by address, and the return addresses of their calls
typedef struct { u64 start, size, frame; } prof_fn; // frame: bytes from the stack pointer up to the frame pointer
static const prof_fn *fns;
static size_t nfns, nrets;
static const u64 *rets;
static u64 lo, hi;
void fprof_code(const prof_fn *f, size_t nf, const u64 *r, size_t nr) {
    fns = f; nfns = nf; rets = r; nrets = nr;
    lo = nf ? f[0].start : 0;
    hi = nf ? f[nf - 1].start + f[nf - 1].size : 0;
}
// ---- what it tells about the interpreter: the thread whose call is profiled, its frames, the function called
typedef struct { const void *vm; u64 tid; int64_t root; int64_t on; } prof_target;
static prof_target target;
void fprof_target(const prof_target *t, prof_target *old) {
    if (old) *old = target;
    // the sampler reads it on this thread or while this thread is suspended: `on` last
    target.on = 0;
    __atomic_signal_fence(__ATOMIC_SEQ_CST);
    target.vm = t->vm; target.tid = t->tid; target.root = t->root;
    __atomic_signal_fence(__ATOMIC_SEQ_CST);
    target.on = t->on;
}

typedef struct { u64 at[MAX]; int64_t n, cut; } prof_out;
typedef struct { u64 pc, sp, fp, lr; } regs;

static int readable(u64 page); // per system: may the 4096 bytes at `page` be read?
typedef struct { u64 ok[4]; int next; } pages;
static int get(pages *g, u64 a, u64 *v, int n) {
    if (a & 7 || a < 4096) return 0;
    for (u64 p = a & ~(u64)4095; p <= ((a + 8 * (u64)n - 1) & ~(u64)4095); p += 4096) {
        if (p == g->ok[0] || p == g->ok[1] || p == g->ok[2] || p == g->ok[3]) continue;
        if (!readable(p)) return 0;
        g->ok[g->next++ & 3] = p;
    }
    memcpy(v, (const void *)(uintptr_t)a, 8 * (size_t)n);
    return 1;
}

static const prof_fn *find(u64 pc) {
    if (pc < lo || pc >= hi) return 0;
    size_t a = 0, b = nfns; // the last function that starts at or before pc
    while (b - a > 1) { size_t m = (a + b) / 2; if (fns[m].start <= pc) a = m; else b = m; }
    return pc - fns[a].start < fns[a].size ? &fns[a] : 0;
}
static int is_ret(u64 x) {
    if (x < lo || x > hi) return 0;
    size_t a = 0, b = nrets;
    while (a < b) { size_t m = (a + b) / 2; if (rets[m] < x) a = m + 1; else b = m; }
    return a < nrets && rets[a] == x;
}
static void put(prof_out *o, u64 x) { if (o->n < MAX) o->at[o->n++] = x; else o->cut = 1; }

#if defined(__x86_64__) && !defined(__APPLE__)
#define SCAN 1 // C code here often has no frame pointers
// Is the return address x behind a call that cannot go to C code: `call` with the start of a function here?
static int inner(u64 x) {
    const uint8_t *c = (const uint8_t *)(uintptr_t)(x - 5);
    int32_t to;
    if (x < lo + 5 || *c != 0xE8) return 0;
    memcpy(&to, c + 1, 4);
    const prof_fn *f = find(x + (u64)(int64_t)to);
    return f && f->start == x + (u64)(int64_t)to;
}
// C code is at the top, with its stack from sp on. Which machine code called it? Look for a return address whose
// frame, of known size, ends at a frame pointer that the chain from fp has; else the first that looks like a frame.
// Calls that have ended leave such addresses too, in parts of the stack that C code has not written: most of them
// are from calls between functions of machine code, and those cannot be the one.
static u64 scan(pages *g, u64 sp, u64 fp, u64 *frame) {
    u64 chain[8], v[2], maybe = 0, at = 0;
    int nc = 0;
    for (u64 f = fp; nc < 8 && f >= sp && get(g, f, v, 1); f = v[0]) {
        chain[nc++] = f;
        if (v[0] <= f) break;
    }
    for (int i = 0; i < 8192; i++, sp += 8) {
        u64 w;
        if (!get(g, sp, &w, 1)) break;
        if (w < lo || w > hi || !is_ret(w) || inner(w)) continue;
        u64 f = sp + 8 + find(w - 1)->frame;
        for (int k = 0; k < nc; k++) if (chain[k] == f) { *frame = f; return w; }
        if (!maybe && get(g, f, v, 2) && v[1] > 4096 && (is_ret(v[1]) || v[0] > f)) { maybe = w; at = f; }
    }
    *frame = at;
    return maybe;
}
#else
#define SCAN 0
#endif

static void walk(regs r, prof_out *o) {
    pages g = {{0}, 0};
    u64 v[2], x;
    const prof_fn *f = find(r.pc);
    if (f) {
        put(o, r.pc + 1); // as a return address: one past the instruction
        u64 off = r.pc - f->start;
        // before the function made its frame, and after it took it down, fp is the one of its caller
#if defined(__x86_64__)
        uint8_t op = *(const uint8_t *)(uintptr_t)r.pc;
        if (off == 0 || op == 0xC3) { if (get(&g, r.sp, &x, 1) && is_ret(x)) put(o, x); }
        else if (off == 1) { if (get(&g, r.sp + 8, &x, 1) && is_ret(x)) put(o, x); }
#else
        uint32_t op;
        memcpy(&op, (const void *)(uintptr_t)r.pc, 4);
        if (off == 0 || op == 0xD65F03C0u) { if (is_ret(r.lr)) put(o, r.lr); }
        else if (off == 4) { if (get(&g, r.sp + 8, &x, 1) && is_ret(x)) put(o, x); }
#endif
    } else {
#if SCAN
        u64 at = 0;
        x = scan(&g, r.sp, r.fp, &at);
        if (!x) return;
        put(o, x);
        r.fp = at;
#elif defined(__aarch64__)
        // a C function without a frame: the return address is still in lr
        if (is_ret(r.lr) && !(get(&g, r.fp, v, 2) && v[1] == r.lr)) put(o, r.lr);
#endif
    }
    u64 fp = r.fp;
    while (!o->cut && get(&g, fp, v, 2)) {
        u64 next = v[0];
        if (is_ret(v[1])) put(o, v[1]);
#if SCAN
        else {
            // called by C code (a thread's start, or sort_by): its caller may be machine code again
            u64 at = 0;
            x = scan(&g, fp + 16, next, &at);
            if (!x || at <= fp) return;
            put(o, x);
            next = at;
        }
#endif
        if (next <= fp || next - fp > ((u64)1 << 30)) return;
        fp = next;
    }
}

int64_t fvm_frames(const void *vm, u64 *out, int64_t cap, int64_t *cut); // vm.c

// The stack of thread tid, which is stopped, with registers r.
static void look(u64 tid, const regs *r, prof_out *o) {
    o->n = o->cut = 0;
    if (target.on && target.tid == tid) o->n = fvm_frames(target.vm, o->at, MAX, &o->cut);
    else if (nfns) walk(*r, o);
}
int64_t fprof_root(void) { return target.root; }
// used by fvm_frames, whose arrays may be moving when the thread is stopped
int fprof_get(u64 a, void *v, size_t n) {
    for (u64 p = a & ~(u64)4095; p < a + n; p += 4096) if (a < 4096 || !readable(p)) return 0;
    memcpy(v, (const void *)(uintptr_t)a, n);
    return 1;
}

// ---- the threads: processor time of each at the last look
typedef struct { u64 tid, ns, seen; } prof_thread;
#define THREADS 4096
static prof_thread threads[THREADS];
static size_t nthreads;
static u64 round_;
static prof_thread *thread_of(u64 tid) {
    for (size_t i = 0; i < nthreads; i++) if (threads[i].tid == tid) { threads[i].seen = round_; return &threads[i]; }
    // one that has ended makes room
    size_t i = 0;
    while (i < nthreads && threads[i].seen + 2 > round_) i++;
    if (i == THREADS) return 0;
    if (i == nthreads) nthreads++;
    threads[i] = (prof_thread){tid, 0, round_};
    return &threads[i];
}

typedef void (*prof_sample)(void *u, const prof_out *o, u64 ns, int64_t vm);
static prof_out out;
#define LEAST 300000 // ns: a thread that used less is looked at later
// A thread that worked and now waits is looked at when it runs again: else its work would count for the wait.

#if defined(__APPLE__)
#include <mach/mach.h>
#include <pthread.h>
#include <time.h>
#include <TargetConditionals.h>
static int readable(u64 page) {
    char b[8];
    vm_size_t n = 0;
    return vm_read_overwrite(mach_task_self(), (vm_address_t)page, 8, (vm_address_t)b, &n) == KERN_SUCCESS && n == 8;
}
u64 fprof_self(void) { return pthread_mach_thread_np(pthread_self()); }
static int regs_of(thread_t t, regs *r) {
#if defined(__aarch64__)
    arm_thread_state64_t s;
    mach_msg_type_number_t n = ARM_THREAD_STATE64_COUNT;
    if (thread_get_state(t, ARM_THREAD_STATE64, (thread_state_t)&s, &n) != KERN_SUCCESS) return 0;
    *r = (regs){arm_thread_state64_get_pc(s), arm_thread_state64_get_sp(s), arm_thread_state64_get_fp(s), arm_thread_state64_get_lr(s)};
#else
    x86_thread_state64_t s;
    mach_msg_type_number_t n = x86_THREAD_STATE64_COUNT;
    if (thread_get_state(t, x86_THREAD_STATE64, (thread_state_t)&s, &n) != KERN_SUCCESS) return 0;
    *r = (regs){s.__rip, s.__rsp, s.__rbp, 0};
#endif
    return 1;
}
void fprof_tick(prof_sample f, void *u, u64 only) {
    thread_act_array_t list;
    mach_msg_type_number_t n;
    u64 self = fprof_self();
    round_++;
    if (task_threads(mach_task_self(), &list, &n) != KERN_SUCCESS) return;
    for (mach_msg_type_number_t i = 0; i < n; i++) {
        thread_t t = list[i];
        prof_thread *p;
        thread_extended_info_data_t e;
        mach_msg_type_number_t ne = THREAD_EXTENDED_INFO_COUNT;
        if (t != self && (!only || t == only) && thread_info(t, THREAD_EXTENDED_INFO, (thread_info_t)&e, &ne) == KERN_SUCCESS && (p = thread_of(t))) {
            u64 ns = e.pth_user_time + e.pth_system_time;
            if (!f) p->ns = ns;
            else if (ns > p->ns + LEAST && e.pth_run_state == TH_STATE_RUNNING && thread_suspend(t) == KERN_SUCCESS) {
                regs r;
                int ok = regs_of(t, &r), vm = target.on && target.tid == t;
                if (ok) look(t, &r, &out);
                thread_resume(t);
                if (ok) f(u, &out, ns - p->ns, vm);
                p->ns = ns;
            }
        }
        mach_port_deallocate(mach_task_self(), t);
    }
    vm_deallocate(mach_task_self(), (vm_address_t)list, n * sizeof *list);
}

#elif defined(_WIN32)
#include <windows.h>
#include <tlhelp32.h>
static int readable(u64 page) {
    char b[8];
    SIZE_T n = 0;
    return ReadProcessMemory(GetCurrentProcess(), (const void *)(uintptr_t)page, b, 8, &n) && n == 8;
}
u64 fprof_self(void) { return GetCurrentThreadId(); }
// Processor time of a thread in ns. GetThreadTimes counts in steps of 15.6 ms, so cycles are used, and how many
// of them a ns has is measured on the sampler's own thread and clock.
static double per_ns(void) {
    static double r;
    if (!r) {
        LARGE_INTEGER f, a, b;
        ULONG64 x, y;
        QueryPerformanceFrequency(&f);
        QueryPerformanceCounter(&a);
        QueryThreadCycleTime(GetCurrentThread(), &x);
        do QueryPerformanceCounter(&b); while ((b.QuadPart - a.QuadPart) * 500 < f.QuadPart); // 2 ms
        QueryThreadCycleTime(GetCurrentThread(), &y);
        r = (double)(y - x) / ((double)(b.QuadPart - a.QuadPart) * 1e9 / (double)f.QuadPart);
        if (!(r > 0.01)) r = 1;
    }
    return r;
}
void fprof_tick(prof_sample f, void *u, u64 only) {
    double rate = per_ns();
    DWORD self = GetCurrentThreadId(), pid = GetCurrentProcessId();
    static DWORD ids[THREADS];
    static size_t n;
    static ULONGLONG listed;
    // the list of threads takes ms: every 20 ms is enough for threads that stay
    if (only) { ids[0] = (DWORD)only; n = 1; listed = 0; }
    else if (!f || GetTickCount64() - listed > 20) {
        HANDLE s = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if (s == INVALID_HANDLE_VALUE) return;
        THREADENTRY32 e = {.dwSize = sizeof e};
        n = 0;
        for (BOOL ok = Thread32First(s, &e); ok; ok = Thread32Next(s, &e)) if (e.th32OwnerProcessID == pid && n < THREADS) ids[n++] = e.th32ThreadID;
        CloseHandle(s);
        listed = GetTickCount64();
    }
    round_++;
    for (size_t i = 0; i < n; i++) {
        if (ids[i] == self) continue;
        HANDLE t = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, FALSE, ids[i]);
        if (!t) continue;
        ULONG64 cycles;
        prof_thread *p;
        if (QueryThreadCycleTime(t, &cycles) && (p = thread_of(ids[i]))) {
            u64 ns = (u64)((double)cycles / rate);
            if (!f) p->ns = ns;
            else if (ns > p->ns + LEAST && SuspendThread(t) != (DWORD)-1) {
                static CONTEXT c;
                memset(&c, 0, sizeof c);
                c.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
                int ok = GetThreadContext(t, &c), vm = target.on && target.tid == ids[i];
#if defined(__x86_64__)
                regs r = {c.Rip, c.Rsp, c.Rbp, 0};
#else
                regs r = {c.Pc, c.Sp, c.Fp, c.Lr};
#endif
                if (ok) look(ids[i], &r, &out);
                ResumeThread(t);
                if (ok) f(u, &out, ns - p->ns, vm);
                p->ns = ns;
            }
        }
        CloseHandle(t);
    }
}

#elif defined(__linux__) && (defined(__x86_64__) || defined(__aarch64__))
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <semaphore.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <time.h>
#include <ucontext.h>
#include <unistd.h>
// The kernel reads the new mask before it looks at `how`: EFAULT when the memory cannot be read, else EINVAL.
static int readable(u64 page) {
    int e = errno;
    int ok = syscall(SYS_rt_sigprocmask, -1, (const void *)(uintptr_t)page, (void *)0, (size_t)8) == -1 && errno != EFAULT;
    errno = e;
    return ok;
}
u64 fprof_self(void) { return (u64)syscall(SYS_gettid); }
// The sampler asks one thread at a time: WAIT until the thread takes the question (READ) and answers with `done`.
enum { NONE, WAIT, READ };
static int state;
static u64 asked;
static int was_vm;
static sem_t done;
static struct sigaction before;
static void on_prof(int s, siginfo_t *i, void *ctx) {
    int e = errno, want = WAIT;
    u64 me = (u64)syscall(SYS_gettid);
    if (__atomic_load_n(&asked, __ATOMIC_ACQUIRE) == me && __atomic_compare_exchange_n(&state, &want, READ, 0, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE)) {
        const ucontext_t *c = ctx;
#if defined(__x86_64__)
        regs r = {(u64)c->uc_mcontext.gregs[REG_RIP], (u64)c->uc_mcontext.gregs[REG_RSP], (u64)c->uc_mcontext.gregs[REG_RBP], 0};
#else
        regs r = {c->uc_mcontext.pc, c->uc_mcontext.sp, c->uc_mcontext.regs[29], c->uc_mcontext.regs[30]};
#endif
        was_vm = target.on && target.tid == me;
        look(me, &r, &out);
        sem_post(&done);
    } else if (before.sa_flags & SA_SIGINFO) { // a profiler of the host
        if (before.sa_sigaction) before.sa_sigaction(s, i, ctx);
    } else if (before.sa_handler != SIG_DFL && before.sa_handler != SIG_IGN) before.sa_handler(s);
    errno = e;
}
static int ask(u64 tid) {
    static int ready;
    if (!ready) {
        ready = 1;
        sem_init(&done, 0, 0);
        struct sigaction a;
        memset(&a, 0, sizeof a);
        a.sa_sigaction = on_prof;
        a.sa_flags = SA_SIGINFO | SA_RESTART | SA_ONSTACK;
        sigaction(SIGPROF, &a, &before); // stays: a late signal must not end the process
    }
    __atomic_store_n(&asked, tid, __ATOMIC_RELEASE);
    __atomic_store_n(&state, WAIT, __ATOMIC_RELEASE);
    if (syscall(SYS_tgkill, getpid(), (pid_t)tid, SIGPROF) != 0) { __atomic_store_n(&state, NONE, __ATOMIC_RELEASE); return 0; }
    struct timespec t;
    clock_gettime(CLOCK_REALTIME, &t);
    t.tv_nsec += 20000000;
    if (t.tv_nsec >= 1000000000) { t.tv_nsec -= 1000000000; t.tv_sec++; }
    int r;
    while ((r = sem_timedwait(&done, &t)) != 0 && errno == EINTR) {}
    if (r != 0) {
        int want = WAIT; // it does not run, or blocks the signal: take the question back
        if (__atomic_compare_exchange_n(&state, &want, NONE, 0, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE)) return 0;
        while (sem_wait(&done) != 0 && errno == EINTR) {} // it is answering
    }
    __atomic_store_n(&state, NONE, __ATOMIC_RELEASE);
    return 1;
}
static int runs(u64 tid) {
    char path[64], b[256];
    snprintf(path, sizeof path, "/proc/self/task/%llu/stat", (unsigned long long)tid);
    int f = open(path, O_RDONLY | O_CLOEXEC);
    if (f < 0) return 0;
    ssize_t n = read(f, b, sizeof b - 1);
    close(f);
    b[n > 0 ? n : 0] = 0;
    char *e = strrchr(b, ')'); // the name may hold anything
    return e && e[1] == ' ' && e[2] == 'R';
}
static void one(prof_sample f, void *u, u64 tid) {
    struct timespec t;
    prof_thread *p;
    if (clock_gettime((clockid_t)((~(unsigned)tid << 3) | 6), &t) != 0 || !(p = thread_of(tid))) return;
    u64 ns = (u64)t.tv_sec * 1000000000u + (u64)t.tv_nsec;
    if (!f) p->ns = ns;
    else if (ns > p->ns + LEAST && runs(tid) && ask(tid)) {
        f(u, &out, ns - p->ns, was_vm);
        p->ns = ns;
    }
}
void fprof_tick(prof_sample f, void *u, u64 only) {
    u64 self = fprof_self();
    round_++;
    if (only) { one(f, u, only); return; }
    DIR *d = opendir("/proc/self/task");
    if (!d) return;
    for (struct dirent *e; (e = readdir(d));) {
        u64 tid = strtoull(e->d_name, 0, 10);
        if (tid && tid != self) one(f, u, tid);
    }
    closedir(d);
}
#else
static int readable(u64 page) { (void)page; return 0; }
u64 fprof_self(void) { return 0; }
void fprof_tick(prof_sample f, void *u, u64 only) { (void)f; (void)u; (void)only; (void)look; (void)thread_of; (void)out; }
#endif
