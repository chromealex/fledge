// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include "table.hpp"

namespace data {

struct Rng {
    std::int64_t state = 0;
    std::vector<std::string> syllables;
};

Rng new_rng();
std::int64_t next(Rng& r);
int rand(Rng& r, int n);
std::string word(Rng& r, int k);
const std::string& pick(Rng& r, const std::vector<std::string>& choices);

constexpr int N_CITIES = 40;
constexpr int N_CUSTOMERS = 30000;
constexpr int N_PRODUCTS = 3000;
constexpr int N_ORDERS = 300000;

struct Dataset {
    std::string cities;
    std::string customers;
    std::string products;
    std::string orders;
};

std::vector<std::string> regions();
std::vector<std::string> tiers();
std::vector<std::string> categories();
std::vector<std::string> statuses();
Dataset generate();
std::int64_t parse_long(const std::string& s);
table::TablePtr load(const std::string& name, const std::string& text);

}  // namespace data
