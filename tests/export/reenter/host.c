#include "lib.h"
#include <stdio.h>
#include <string.h>

static void quiet(void *ctx, const char *e) {
	(void)ctx;
	(void)e;
}

int host_back(void) {
	get();
	const char *e = lib_error();
	printf("inner %s\n", e && strstr(e, "FDG1020") ? "FDG1020" : "no error");
	return 7;
}

int main(void) {
	lib_on_error(quiet, 0); // a debug library would print each error
	printf("outer %d\n", get());
	return 0;
}
