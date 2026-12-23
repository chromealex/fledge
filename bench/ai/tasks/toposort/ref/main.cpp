#include <functional>
#include <iostream>
#include <map>
#include <queue>
#include <set>
#include <sstream>
#include <string>
#include <vector>

int main() {
    std::map<std::string, std::set<std::string>> deps;
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.find_first_not_of(" \t\r") == std::string::npos) continue;
        auto c = line.find(':');
        std::istringstream name_in(line.substr(0, c));
        std::string name;
        name_in >> name;
        deps[name];
        std::istringstream in(line.substr(c + 1));
        std::string d;
        while (in >> d) {
            deps[d];
            deps[name].insert(d);
        }
    }
    std::map<std::string, std::vector<std::string>> users;
    std::map<std::string, size_t> waiting;
    std::priority_queue<std::string, std::vector<std::string>, std::greater<std::string>> ready;
    for (auto& [n, ds] : deps) {
        waiting[n] = ds.size();
        for (auto& d : ds) users[d].push_back(n);
        if (ds.empty()) ready.push(n);
    }
    std::vector<std::string> order;
    while (!ready.empty()) {
        std::string n = ready.top();
        ready.pop();
        order.push_back(n);
        for (auto& u : users[n])
            if (--waiting[u] == 0) ready.push(u);
    }
    if (order.size() != deps.size()) {
        std::cout << "cycle\n";
        return 0;
    }
    std::string out;
    for (auto& n : order) out += n + '\n';
    std::cout << out;
}
