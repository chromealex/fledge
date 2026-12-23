#include <iostream>
#include <sstream>
#include <string>

const int MONTHS[12] = {31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};

bool leap(long y) { return y % 4 == 0 && (y % 100 != 0 || y % 400 == 0); }

long days(const std::string& date) {
    long y = std::stol(date.substr(0, 4)), m = std::stol(date.substr(5, 2)), d = std::stol(date.substr(8, 2));
    long n = 0;
    for (long year = 1; year < y; year++) n += leap(year) ? 366 : 365;
    for (long month = 1; month < m; month++) {
        n += MONTHS[month - 1];
        if (month == 2 && leap(y)) n += 1;
    }
    return n + d - 1;
}

int main() {
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream in(line);
        std::string a, b;
        if (!(in >> a >> b)) continue;
        std::cout << days(b) - days(a) << '\n';
    }
}
