#include <algorithm>
#include <cstdint>
#include <iostream>
#include <string>
#include <vector>

struct Person {
    int32_t id, score;
    std::string name;
};

static int64_t check(const std::vector<Person> &people) {
    int64_t h = 0;
    for (auto &p : people) h = (h * 31 + p.id) % 1000000007;
    return h;
}

int main() {
    std::vector<Person> people;
    int64_t x = 42;
    for (int32_t i = 0; i < 1000000; i++) {
        x = (x * 1103515245 + 12345) % 2147483648;
        people.push_back({i, int32_t(x / 1024 % 100000), "user" + std::to_string(x % 900000)});
    }
    std::stable_sort(people.begin(), people.end(), [](auto &a, auto &b) { return a.score > b.score; });
    std::cout << check(people) << "\n";
    std::stable_sort(people.begin(), people.end(), [](auto &a, auto &b) { return a.name < b.name; });
    std::cout << check(people) << "\n";
}
