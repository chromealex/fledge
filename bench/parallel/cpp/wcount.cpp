// wcount: count words with tbb::parallel_for over slices of the file into per-thread std::unordered_maps
// (tbb::enumerable_thread_specific), merged at the end.
#include <tbb/tbb.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

using Counts = std::unordered_map<std::string_view, int64_t>;

static bool is_space(char c) { return c == ' ' || c == '\n' || c == '\t' || c == '\r' || c == '\v' || c == '\f'; }

int main(int argc, char **argv) {
    const char *t = getenv("THREADS");
    tbb::global_control limit(tbb::global_control::max_allowed_parallelism, t ? atoi(t) : 28);
    std::ifstream f(argv[1], std::ios::binary);
    std::string text((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
    size_t size = text.size();

    // slices of the file; a word belongs to the slice where it starts
    const size_t parts = 1024;
    tbb::enumerable_thread_specific<Counts> local;
    tbb::enumerable_thread_specific<int64_t> words(0);
    tbb::parallel_for(size_t(0), parts, [&](size_t p) {
        size_t lo = size * p / parts, hi = size * (p + 1) / parts;
        while (lo > 0 && lo < size && !is_space(text[lo - 1]))
            lo++;
        Counts &m = local.local();
        int64_t &n = words.local();
        size_t i = lo;
        while (i < hi) {
            while (i < hi && is_space(text[i]))
                i++;
            if (i >= hi)
                break;
            size_t s = i;
            while (i < size && !is_space(text[i]))
                i++;
            m[std::string_view(text).substr(s, i - s)]++;
            n++;
        }
    });

    Counts all;
    local.combine_each([&](const Counts &m) {
        for (auto &[w, c] : m)
            all[w] += c;
    });
    int64_t total = words.combine(std::plus<int64_t>());
    std::vector<std::pair<std::string_view, int64_t>> list(all.begin(), all.end());
    std::sort(list.begin(), list.end(), [](auto &a, auto &b) { return a.second != b.second ? a.second > b.second : a.first < b.first; });
    printf("words %lld distinct %zu\n", (long long)total, list.size());
    for (size_t i = 0; i < list.size() && i < 10; i++)
        printf("%.*s %lld\n", (int)list[i].first.size(), list[i].first.data(), (long long)list[i].second);
}
