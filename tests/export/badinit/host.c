#include "lib.h"
#include <stdio.h>
#include <string.h>

static void quiet(void *ctx, const char *e) {
	(void)ctx;
	(void)e;
}

int main(void) {
	lib_on_error(quiet, 0); // a debug library would print each error
	for (int k = 0; k < 2; k++) {
		get();
		const char *e = lib_error();
		printf("%s\n", e && strstr(e, "FDG1001") ? "FDG1001" : "no error");
	}
	return 0;
}
