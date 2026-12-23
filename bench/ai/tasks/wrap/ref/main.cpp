#include <iostream>
#include <iterator>
#include <sstream>
#include <string>
#include <vector>

std::string justify(const std::vector<std::string>& words, size_t width) {
    std::vector<std::vector<std::string>> lines(1);
    size_t size = 0;
    for (const auto& w : words) {
        if (!lines.back().empty() && size + 1 + w.size() > width) {
            lines.emplace_back();
            size = 0;
        }
        size += w.size() + (lines.back().empty() ? 0 : 1);
        lines.back().push_back(w);
    }
    std::string out;
    for (size_t i = 0; i < lines.size(); i++) {
        const auto& l = lines[i];
        if (i) out += '\n';
        if (i == lines.size() - 1 || l.size() == 1) {
            for (size_t j = 0; j < l.size(); j++) out += (j ? " " : "") + l[j];
            continue;
        }
        size_t gaps = l.size() - 1, spaces = width;
        for (const auto& w : l) spaces -= w.size();
        for (size_t j = 0; j < gaps; j++) out += l[j] + std::string(spaces / gaps + (j < spaces % gaps ? 1 : 0), ' ');
        out += l[gaps];
    }
    return out;
}

int main(int argc, char** argv) {
    size_t width = std::stoul(argv[1]);
    std::string text((std::istreambuf_iterator<char>(std::cin)), std::istreambuf_iterator<char>());
    std::vector<std::string> paras, cur;
    size_t pos = 0;
    while (pos <= text.size()) {
        size_t nl = text.find('\n', pos);
        if (nl == std::string::npos) nl = text.size();
        std::string line = text.substr(pos, nl - pos);
        pos = nl + 1;
        std::vector<std::string> ws;
        std::string w;
        for (size_t i = 0; i <= line.size(); i++) {
            char c = i < line.size() ? line[i] : ' ';
            if (c == ' ' || c == '\t' || c == '\r') {
                if (!w.empty()) ws.push_back(w), w.clear();
            } else w += c;
        }
        if (!ws.empty()) cur.insert(cur.end(), ws.begin(), ws.end());
        else if (!cur.empty()) paras.push_back(justify(cur, width)), cur.clear();
    }
    if (!cur.empty()) paras.push_back(justify(cur, width));
    for (size_t i = 0; i < paras.size(); i++) std::cout << (i ? "\n\n" : "") << paras[i];
    if (!paras.empty()) std::cout << '\n';
}
