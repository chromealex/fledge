#include "lib.h"
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#ifndef _WIN32
#include <sys/resource.h>
#endif

static int calls;
int host_ready(void) { return __atomic_add_fetch(&calls, 1, __ATOMIC_SEQ_CST) <= 100 ? 9 : 1; }

static void quiet(void *ctx, const char *e) {
	(void)ctx;
	(void)e;
}

static void *work(void *arg) {
	long failed = 0, wrong = 0;
	for (int n = 0; n < 200;) {
		int r = get(7);
		const char *e = lib_error();
		if (e) {
			failed++;
			if (!strstr(e, "FDG1001")) wrong++;
		} else {
			n++;
			if (r != 21 + 6 + 2 + 1) wrong++;
		}
	}
	lib_thread_end();
	((long *)arg)[0] = failed;
	((long *)arg)[1] = wrong;
	return 0;
}

int main(void) {
	lib_on_error(quiet, 0); // a debug library would print each error
	pthread_t t[4];
	long r[4][2], failed = 0, wrong = 0;
	for (int k = 0; k < 4; k++) pthread_create(&t[k], 0, work, r[k]);
	for (int k = 0; k < 4; k++) {
		pthread_join(t[k], 0);
		failed += r[k][0];
		wrong += r[k][1];
	}
	long mb = 0;
#ifndef _WIN32
	struct rusage u;
	getrusage(RUSAGE_SELF, &u);
#ifdef __APPLE__
	mb = u.ru_maxrss >> 20;
#else
	mb = u.ru_maxrss >> 10;
#endif
#endif
	// 100 tables of 4 MB would be 400 MB
	printf("failed %ld, wrong %ld, %s\n", failed, wrong, mb < 150 ? "freed" : "kept");
	if (mb >= 150) fprintf(stderr, "%ld MB\n", mb);
	return 0;
}
