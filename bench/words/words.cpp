#include <algorithm>
#include <cstdint>
#include <iostream>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

static std::string word(int32_t n) {
    std::string s;
    do {
        s += char('a' + n % 26);
        n /= 26;
    } while (n);
    return s;
}

int main() {
    std::vector<std::string> words;
    int64_t x = 42;
    for (int i = 0; i < 3000000; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        words.push_back(word(int32_t((x / 64 % 300) * (x / 65536 % 300))));
    }
    std::string text;
    for (size_t i = 0; i < words.size(); i++) {
        if (i) text += ' ';
        text += words[i];
    }

    std::unordered_map<std::string_view, int32_t> counts;
    std::string_view t = text;
    for (size_t i = 0;;) {
        size_t e = t.find(' ', i);
        counts[t.substr(i, e - i)]++;
        if (e == t.npos) break;
        i = e + 1;
    }
    std::vector<std::pair<std::string_view, int32_t>> top(counts.begin(), counts.end());
    std::sort(top.begin(), top.end(), [](auto &a, auto &b) { return a.second != b.second ? a.second > b.second : a.first < b.first; });
    std::cout << top.size() << "\n";
    for (int i = 0; i < 10; i++) std::cout << top[i].first << " " << top[i].second << "\n";
}
