#include "lib.h"
#include <stdio.h>

int main(void) {
	ma_Vec3 a = {1.5f, 2.0f, 3.0f};
	mb_Vec3 b = {2, 5, 7};
	lib_Vec3 v = {4};
	Grid g = {6};
	printf("%g %lld %d %d %d\n", fa(a), (long long)fb(b), fl(v, g), mode_a(ea_Mode_Slow), mode_b(eb_Mode_Left));
	return 0;
}
