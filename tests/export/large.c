// Calls the functions of large.fdg many times from four threads: right results, also after runtime errors.
#include <pthread.h>
#include <stdio.h>
#include "large.h"
static void *go(void *x) {
    int bad = 0;
    for (int i = 0; i < 200; i++) {
        if (total(1200) != 3902) bad++;
        if (total(4) != 26) bad++;
        if (i % 8 == 0) {
            stop(1200);
            if (!large_error()) bad++;
        }
    }
    *(int *)x = bad;
    return 0;
}
int main(void) {
    int bad[4], sum = 0;
    pthread_t t[4];
    for (int i = 0; i < 4; i++) pthread_create(&t[i], 0, go, &bad[i]);
    for (int i = 0; i < 4; i++) { pthread_join(t[i], 0); sum += bad[i]; }
    printf("%d\n", sum);
    return 0;
}
