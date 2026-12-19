// Tells bad memory accesses from stack overflows, for run.py on macOS (DYLD_INSERT_LIBRARIES). The handlers of Fledge
// programs report both as FDG1009, so a real crash would look like recursion that is too deep. This library stands
// before their handler of SIGSEGV and SIGBUS: an address that is not at the end of the stack of the thread gives a
// line "FAULT-OUTSIDE-STACK" on stderr, then the handler goes on as always.
#define _DARWIN_C_SOURCE
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ucontext.h>
#include <unistd.h>
static struct sigaction theirs[32];
static void mine(int s, siginfo_t *i, void *u) {
    uintptr_t at = (uintptr_t)i->si_addr, top = (uintptr_t)pthread_get_stackaddr_np(pthread_self());
    uintptr_t low = top - pthread_get_stacksize_np(pthread_self());
    // the guard below the stack, with room for a large frame that steps over its start
    if (at < low - ((uintptr_t)1 << 20) || at > low + ((uintptr_t)64 << 10)) {
        char m[200];
        int n = snprintf(m, sizeof m, "FAULT-OUTSIDE-STACK signal %d address 0x%lx stack 0x%lx-0x%lx\n", s, (unsigned long)at, (unsigned long)low, (unsigned long)top);
        (void)!write(2, m, (size_t)n);
    }
    struct sigaction *t = &theirs[s];
    if (t->sa_flags & SA_SIGINFO) t->sa_sigaction(s, i, u);
    else if (t->sa_handler == SIG_DFL || t->sa_handler == SIG_IGN) signal(s, SIG_DFL);
    else t->sa_handler(s);
}
static int my_sigaction(int s, const struct sigaction *a, struct sigaction *old) {
    if ((s != SIGSEGV && s != SIGBUS) || !a) return sigaction(s, a, old);
    struct sigaction before = theirs[s], b = *a;
    theirs[s] = *a;
    b.sa_sigaction = mine;
    b.sa_flags |= SA_SIGINFO;
    int r = sigaction(s, &b, old);
    if (old && old->sa_sigaction == mine) *old = before;
    return r;
}
__attribute__((used, section("__DATA,__interpose"))) static const struct { const void *new, *old; } pairs[] = { { (const void *)my_sigaction, (const void *)sigaction } };
