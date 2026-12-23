#include <algorithm>
#include <iostream>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

int main() {
    std::ios::sync_with_stdio(false);
    std::vector<std::pair<long long, long long>> ivs;
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream in(line);
        long long a, b;
        if (in >> a >> b) ivs.push_back({a, b});
    }
    std::sort(ivs.begin(), ivs.end());
    std::vector<std::pair<long long, long long>> merged;
    for (auto [a, b] : ivs) {
        if (!merged.empty() && a <= merged.back().second) merged.back().second = std::max(merged.back().second, b);
        else merged.push_back({a, b});
    }
    std::string out;
    long long total = 0;
    for (auto [a, b] : merged) {
        out += std::to_string(a) + ' ' + std::to_string(b) + '\n';
        total += b - a;
    }
    out += "total " + std::to_string(total) + '\n';
    std::cout << out;
}
