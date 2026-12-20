// Check the thread's allocations directly. The process may cache released pages.
#include "../../src/runtime.c"
#include <assert.h>

int main(void) {
    static char data[TN_CSTR_BIG];
    const int64_t before = tn_awake;
    for (int i = 0; i < 3; i++) {
        tn_lib_frame f;
        tn_lib_enter(&f, 1);
        tn_side side;
        tn_side_enter_f(&side);
        tn_pend(&side, tn_alloc_in(&side, 32), 32);
        (void)tn_alloc_slow(2 * TN_CSTR_BIG);
        tn_side_exit(&side);
        char buf[64];
        char *str = tn_cstr_at(tn_mk(data, sizeof data), buf, 0);
        assert(tn_fspare && tn_texts.at && str == tn_cstr_ring[0].p);
        tn_lib_thread_end(); // ignored until the host regains control
        assert(tn_lib_ready && str == tn_cstr_ring[0].p && tn_awake == before + 1);
        tn_lib_leave(&f);
        tn_lib_keep();
        tn_lib_thread_end();
        tn_lib_thread_end();
        assert(!tn_lib_ready && tn_awake == before);
        assert(!tn_now_chunk && !tn_lib_other.chunk && !tn_spare);
        if (tn_fspare || tn_texts.at || tn_cstr_ring[0].p) {
            fprintf(stderr, "thread_end retained loop lists=%d, text table=%d, C string bytes=%zu\n",
                    !!tn_fspare, !!tn_texts.at, tn_cstr_ring[0].cap);
            return 1;
        }
    }
    return 0;
}
