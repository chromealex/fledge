#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

int main() {
    std::map<std::string, long long> stock;
    std::vector<std::pair<std::string, long long>> done;
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream in(line);
        std::string cmd, item;
        long long n;
        if (!(in >> cmd)) continue;
        if (cmd == "report") {
            long long items = 0, units = 0;
            for (const auto& [k, v] : stock)
                if (v > 0) items++, units += v;
            std::cout << "report: " << items << " items, " << units << " units\n";
            continue;
        }
        if (cmd == "undo") {
            if (done.empty()) {
                std::cout << "error: nothing to undo\n";
            } else {
                stock[done.back().first] -= done.back().second;
                done.pop_back();
            }
            continue;
        }
        in >> item >> n;
        if (cmd == "add") {
            stock[item] += n;
            done.push_back({item, n});
        } else if (cmd == "remove") {
            if (stock[item] < n) {
                std::cout << "error: not enough " << item << '\n';
            } else {
                stock[item] -= n;
                done.push_back({item, -n});
            }
        }
    }
    for (const auto& [item, n] : stock)
        if (n > 0) std::cout << item << ' ' << n << '\n';
}
