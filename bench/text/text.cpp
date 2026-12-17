#include <cctype>
#include <charconv>
#include <cstdint>
#include <iostream>
#include <string>
#include <string_view>
#include <vector>

static std::vector<std::string_view> split(std::string_view s, char sep) {
    std::vector<std::string_view> out;
    for (size_t i = 0;;) {
        size_t e = s.find(sep, i);
        out.push_back(s.substr(i, e - i));
        if (e == s.npos) return out;
        i = e + 1;
    }
}

int main() {
    std::string csv;
    int64_t x = 42;
    for (int i = 0; i < 1000000; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        csv += std::to_string(i);
        csv += ",item";
        csv += std::to_string(x % 5000);
        csv += ',';
        csv += std::to_string(x / 5000 % 1000);
        csv += '\n';
    }
    std::cout << csv.size() << "\n";

    int64_t total = 0;
    std::vector<std::string> out;
    for (auto line : split(std::string_view(csv).substr(0, csv.size() - 1), '\n')) {
        auto cells = split(line, ',');
        int64_t price = 0;
        std::from_chars(cells[2].data(), cells[2].data() + cells[2].size(), price);
        if (price >= 100) {
            total += price;
            std::string s(cells[1]);
            for (char &c : s) c = (char)std::toupper((unsigned char)c);
            s += '=';
            s += cells[2];
            out.push_back(std::move(s));
        }
    }
    std::string result;
    for (size_t i = 0; i < out.size(); i++) {
        if (i) result += ';';
        result += out[i];
    }
    std::cout << total << "\n" << result.size() << "\n" << result.substr(0, 60) << "\n";
}
