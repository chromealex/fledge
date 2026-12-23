#include <iostream>
#include <map>
#include <sstream>
#include <string>

int main() {
    std::map<std::string, long long> stock;
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream in(line);
        std::string cmd, item;
        long long n;
        if (!(in >> cmd)) continue;
        in >> item >> n;
        if (cmd == "add") {
            stock[item] += n;
        } else if (cmd == "remove") {
            if (stock[item] < n) std::cout << "error: not enough " << item << '\n';
            else stock[item] -= n;
        }
    }
    for (const auto& [item, n] : stock)
        if (n > 0) std::cout << item << ' ' << n << '\n';
}
