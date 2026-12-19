#include "lib.h"
#include <pthread.h>
#include <stdio.h>

static long long sums[8];

static void *work(void *arg) {
	long long k = (long long)(intptr_t)arg, s = 0;
	for (int i = 0; i < 200000; i++) s += look(i + (int)k) + name_len(i % 1024);
	sums[k] = s;
	lib_thread_end();
	return 0;
}

int main(void) {
	pthread_t t[8];
	for (int k = 0; k < 8; k++) pthread_create(&t[k], 0, work, (void *)(intptr_t)k);
	long long all = 0;
	for (int k = 0; k < 8; k++) {
		pthread_join(t[k], 0);
		all += sums[k];
	}
	printf("%d %d %d %lld\n", look(31), name_len(3), name_len(600), all);
	return 0;
}
