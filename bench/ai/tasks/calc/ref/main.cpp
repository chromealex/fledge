#include <cstdint>
#include <iostream>
#include <iterator>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

struct Tok {
    char op;  // 0 for a number
    int64_t num;
};

struct Parser {
    std::vector<Tok> ts;
    size_t pos = 0;
    bool bad = false;

    char peek() const { return pos < ts.size() ? (ts[pos].op ? ts[pos].op : 'n') : 0; }

    int64_t expr() {
        int64_t v = term();
        while (!bad && (peek() == '+' || peek() == '-')) {
            char op = ts[pos++].op;
            int64_t w = term();
            v = op == '+' ? v + w : v - w;
        }
        return v;
    }
    int64_t term() {
        int64_t v = unary();
        while (!bad && (peek() == '*' || peek() == '/')) {
            char op = ts[pos++].op;
            int64_t w = unary();
            if (bad) return 0;
            if (op == '*') v *= w;
            else if (w == 0) { bad = true; return 0; }
            else v /= w;
        }
        return v;
    }
    int64_t unary() {
        char t = peek();
        if (t == '-') { pos++; return -unary(); }
        if (t == '(') {
            pos++;
            int64_t v = expr();
            if (peek() != ')') { bad = true; return 0; }
            pos++;
            return v;
        }
        if (t == 'n') return ts[pos++].num;
        bad = true;
        return 0;
    }
};

std::optional<int64_t> eval(const std::string& line) {
    Parser p;
    for (size_t i = 0; i < line.size();) {
        char c = line[i];
        if (c == ' ' || c == '\t') i++;
        else if (c >= '0' && c <= '9') {
            size_t s = i;
            while (i < line.size() && line[i] >= '0' && line[i] <= '9') i++;
            if (i - s > 12) return std::nullopt;
            p.ts.push_back({0, std::stoll(line.substr(s, i - s))});
        } else if (std::string("+-*/()").find(c) != std::string::npos) {
            p.ts.push_back({c, 0});
            i++;
        } else return std::nullopt;
    }
    int64_t v = p.expr();
    if (p.bad || p.pos != p.ts.size()) return std::nullopt;
    return v;
}

int main() {
    std::string text((std::istreambuf_iterator<char>(std::cin)), std::istreambuf_iterator<char>());
    std::stringstream in(text);
    std::string line;
    while (std::getline(in, line)) {
        if (line.find_first_not_of(" \t") == std::string::npos) continue;
        auto v = eval(line);
        if (v) std::cout << *v << '\n';
        else std::cout << "error\n";
    }
}
