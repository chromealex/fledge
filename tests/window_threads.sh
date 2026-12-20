#!/bin/bash
# std/window.c stops a program that uses a window on another thread than the one that opened it. In C, because the
# compiler refuses most such programs itself. Usage: tests/window_threads.sh [path to fledge, not used]
cd "$(dirname "$0")/.." || exit 1
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP window_threads: needs pthreads"; exit 0 ;; esac
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/t.c" <<'C'
#include "std/window.c"
#include <pthread.h>
#include <time.h>
int64_t tn_monotonic(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}
void tn_cap_need(int32_t kind, const char *what) { (void)kind; (void)what; }
static int which;
static void use(void *w) {
    unsigned char px[64] = { 0 };
    switch (which) {
    case 0: fdg_window_frame(w, px); break;
    case 1: fdg_window_key(w, "a", 0); break;
    case 2: fdg_window_mouse(w, 0); break;
    case 3: fdg_window_button(w, 1, 0); break;
    case 4: fdg_window_feed_key(w, "a", 1); break;
    case 5: fdg_window_feed_mouse(w, 1, 1, 1, 1); break;
    case 6: fdg_window_pixel_size(w, 0); break;
    case 7: fdg_window_resized(w); break;
    case 8: fdg_window_native_kind(w); break;
    case 9: fdg_window_close(w); break;
    }
}
static void *other(void *w) { use(w); return 0; }
static void *own(void *a) { void *w = fdg_window_open("t", 4, 4, 0); use(w); fdg_window_close(w); return a; }
int main(int c, char **v) {
    which = atoi(v[2]);
    void *w = fdg_window_open("t", 4, 4, 0);
    pthread_t t;
    pthread_create(&t, 0, v[1][0] == 'x' ? other : own, w);
    pthread_join(t, 0);
    use(w);
    puts("done");
    return c == 0;
}
C
cc=${CC:-cc}
$cc -O1 -w -I. "$tmp/t.c" -o "$tmp/t" -lm -ldl -pthread || { echo "FAIL window_threads: cc"; exit 1; }
bad=0
for k in 0 1 2 3 4 5 6 7 8 9; do
    out=$("$tmp/t" own $k 2>&1); st=$?
    [ $st = 0 ] && [ "$out" = "done" ] || { echo "FAIL window_threads: call $k on its own thread: exit $st, $out"; bad=1; }
    out=$("$tmp/t" x $k 2>&1); st=$?
    [ $st = 101 ] && [[ "$out" == *"a window belongs to the thread that opened it"* ]] || { echo "FAIL window_threads: call $k on another thread: exit $st, $out"; bad=1; }
done
[ $bad = 0 ] && echo "window_threads: all passed"
exit $bad
