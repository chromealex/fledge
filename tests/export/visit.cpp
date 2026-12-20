#include "visit.h"
#include <cstdint>
#include <string>

static int failures;
static void count_assertions(void *, const char *json) {
    if (std::string(json).find("FDG1008") != std::string::npos) ++failures;
}

extern "C" int32_t inspect_text(const char *text, int32_t level) {
    std::string original(text);
    visit_thread_end(); // ignored while the call is active
    if (level > 0) {
        std::string inner(original.size() + 257, char('A' + level));
        visit(fl_cstr(inner.c_str()), -1);
        if (!visit_error() || original != text) return -1;
        int32_t n = visit(fl_cstr(inner.c_str()), level - 1);
        if (visit_error() || n != int32_t(inner.size())) return -2;
        if (original != text) return -3;
    }
    return int32_t(original.size());
}

int main() {
    visit_on_error(count_assertions, nullptr);
    for (int size : {63, 64, 65535, 65536, 131072}) {
        std::string outer(size, 'x');
        for (int i = 0; i < 3; i++) {
            int32_t n = visit(fl_cstr(outer.c_str()), 3);
            if (visit_error() || n != size) return 1;
        }
        visit_thread_end();
        visit_thread_end();
    }
    return failures == 45 ? 0 : 2; // three expected inner assertions per visit
}
