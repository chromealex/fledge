// For tools/order_interp.sh: a library that is loaded into fledge-interp (DYLD_INSERT_LIBRARIES) and writes the
// offsets of its functions to $ORDER_OUT in the order of their first calls. $ORDER_FUNCS holds all offsets (hex, one
// per line). The code is replaced by a copy that has a trap at the start of each function; a trap that was reached is
// taken out again. So it sees every function of the plain build, those in C and in Rust's std too.
#include <libkern/OSCacheControl.h>
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

static char *base, *alias;
static size_t len;
static uint32_t *was; // the first instruction of each function, 0 elsewhere
static FILE *out;

static void trap(int sig, siginfo_t *i, void *u) {
	size_t at = (char *)((ucontext_t *)u)->uc_mcontext->__ss.__pc - base;
	(void)i;
	if (at >= len || !was[at / 4]) { signal(sig, SIG_DFL); return; }
	if (*(uint32_t *)(alias + at) != was[at / 4]) {
		*(uint32_t *)(alias + at) = was[at / 4];
		sys_icache_invalidate(base + at, 4);
		fprintf(out, "%zx\n", at);
		fflush(out);
	}
}

static void need(int ok, const char *what) { if (!ok) { perror(what); _Exit(3); } }

__attribute__((constructor)) static void start(void) {
	const char *name = getprogname(), *funcs = getenv("ORDER_FUNCS"), *to = getenv("ORDER_OUT");
	if (strcmp(name, "fledge-interp")) return;
	const struct mach_header_64 *m = 0;
	for (unsigned i = 0; i < _dyld_image_count(); i++)
		if ((m = (void *)_dyld_get_image_header(i))->filetype == MH_EXECUTE) break;
	const char *c = (const char *)(m + 1);
	for (unsigned k = 0; k < m->ncmds; k++, c += ((struct load_command *)c)->cmdsize)
		if (((struct load_command *)c)->cmd == LC_SEGMENT_64 && !strcmp(((struct segment_command_64 *)c)->segname, "__TEXT")) len = ((struct segment_command_64 *)c)->vmsize;
	base = (char *)m;
	was = calloc(len / 4, 4);
	need((out = fopen(to, "w")) != 0, to);
	alias = mmap(0, len, PROT_READ | PROT_WRITE, MAP_ANON | MAP_SHARED, -1, 0);
	need(alias != MAP_FAILED, "mmap");
	memcpy(alias, base, len);
	FILE *f = fopen(funcs, "r");
	need(f != 0, funcs);
	for (size_t at; fscanf(f, "%zx", &at) == 1;)
		if (at < len && !was[at / 4]) { was[at / 4] = *(uint32_t *)(alias + at); *(uint32_t *)(alias + at) = 0xd4200000; }
	fclose(f);
	struct sigaction a = {.sa_sigaction = trap, .sa_flags = SA_SIGINFO | SA_ONSTACK};
	sigaction(SIGTRAP, &a, 0);
	vm_address_t to_at = (vm_address_t)base;
	vm_prot_t cur, max;
	kern_return_t r = vm_remap(mach_task_self(), &to_at, len, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE, mach_task_self(), (vm_address_t)alias, 0, &cur, &max, VM_INHERIT_NONE);
	if (r) { fprintf(stderr, "vm_remap: %s\n", mach_error_string(r)); _Exit(3); }
	need(!mprotect(base, len, PROT_READ | PROT_EXEC), "mprotect");
	sys_icache_invalidate(base, len);
}
