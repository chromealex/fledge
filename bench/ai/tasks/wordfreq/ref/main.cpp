#include <algorithm>
#include <cctype>
#include <iostream>
#include <iterator>
#include <string>
#include <unordered_map>
#include <vector>

int main(int argc, char** argv) {
    std::size_t n = std::stoul(argv[1]);
    std::string text((std::istreambuf_iterator<char>(std::cin)), std::istreambuf_iterator<char>());
    std::unordered_map<std::string, int> counts;
    std::string w;
    for (std::size_t i = 0; i <= text.size(); i++) {
        unsigned char c = i < text.size() ? text[i] : 0;
        if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')) {
            w += static_cast<char>(std::tolower(c));
        } else if (!w.empty()) {
            counts[w]++;
            w.clear();
        }
    }
    std::vector<std::pair<std::string, int>> es(counts.begin(), counts.end());
    std::sort(es.begin(), es.end(), [](const auto& a, const auto& b) {
        return a.second != b.second ? a.second > b.second : a.first < b.first;
    });
    for (std::size_t i = 0; i < n && i < es.size(); i++) std::cout << es[i].first << ' ' << es[i].second << '\n';
}
