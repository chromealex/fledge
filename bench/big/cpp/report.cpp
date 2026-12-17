#include "report.hpp"

#include <algorithm>
#include <unordered_map>

namespace report {

namespace {

std::string rtrim(const std::string& s) {
    std::size_t n = s.size();
    while (n > 0 && s[n - 1] == ' ') {
        n -= 1;
    }
    return s.substr(0, n);
}

std::string spaces(int n) {
    return std::string(static_cast<std::size_t>(std::max(n, 0)), ' ');
}

std::string dashes(int n) {
    return std::string(static_cast<std::size_t>(std::max(n, 0)), '-');
}

std::string join(const std::vector<std::string>& parts, const std::string& sep) {
    std::string out;
    for (std::size_t i = 0; i < parts.size(); ++i) {
        if (i > 0) {
            out += sep;
        }
        out += parts[i];
    }
    return out;
}

// text of a cell of the result: column c of stored row r
std::string cell(const exec::Result& res, int c, int r) {
    if (res.is_text[c]) {
        return res.texts[c][r];
    }
    return std::to_string(res.ints[c][r]);
}

const table::Table& find(const table::Db& db, const std::string& name) {
    return *db.tables[table::find_table(db, name)];
}

}  // namespace

std::string pad_right(const std::string& s, int w) {
    return s + spaces(w - static_cast<int>(s.size()));
}

std::string pad_left(const std::string& s, int w) {
    return spaces(w - static_cast<int>(s.size())) + s;
}

// The lines printed for the result of a statement.
std::vector<std::string> format_result(const exec::Result& res) {
    if (!res.err.empty()) {
        return {"error: " + res.err};
    }
    if (!res.is_table) {
        return res.lines;
    }
    int n = static_cast<int>(res.order.size());
    int shown = std::min(n, MAX_SHOWN);
    int nc = static_cast<int>(res.names.size());
    std::vector<int> widths;
    for (int c = 0; c < nc; ++c) {
        int w = static_cast<int>(res.names[c].size());
        for (int i = 0; i < shown; ++i) {
            w = std::max(w, static_cast<int>(cell(res, c, res.order[i]).size()));
        }
        widths.push_back(w);
    }
    std::vector<std::string> lines;
    std::vector<std::string> head;
    std::vector<std::string> rule;
    for (int c = 0; c < nc; ++c) {
        head.push_back(pad_right(res.names[c], widths[c]));
        rule.push_back(dashes(widths[c]));
    }
    lines.push_back(rtrim(join(head, " | ")));
    lines.push_back(join(rule, "-+-"));
    for (int i = 0; i < shown; ++i) {
        std::vector<std::string> cells;
        for (int c = 0; c < nc; ++c) {
            std::string s = cell(res, c, res.order[i]);
            if (res.is_text[c]) {
                cells.push_back(pad_right(s, widths[c]));
            } else {
                cells.push_back(pad_left(s, widths[c]));
            }
        }
        lines.push_back(rtrim(join(cells, " | ")));
    }
    if (n > MAX_SHOWN) {
        lines.push_back("...");
    }
    lines.push_back("(" + std::to_string(n) + " rows)");
    return lines;
}

// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
std::string dollars(std::int64_t cents) {
    std::string sign;
    std::int64_t v = cents;
    if (v < 0) {
        sign = "-";
        v = -v;
    }
    std::int64_t frac = v % 100;
    std::string f = std::to_string(frac);
    if (frac < 10) {
        f = "0" + f;
    }
    return sign + std::to_string(v / 100) + "." + f;
}

// Customers and revenue per region, computed with the table functions directly.
std::vector<std::string> region_report(const table::Db& db) {
    const std::vector<std::string> regions{"north", "south", "east", "west", "center"};
    const table::Table& cities = find(db, "cities");
    const table::Table& customers = find(db, "customers");
    const table::Table& products = find(db, "products");
    const table::Table& orders = find(db, "orders");
    const int nr = static_cast<int>(regions.size());

    // city id -> region number
    std::unordered_map<std::int64_t, int> city_region;
    int c_id = table::col_index(cities, "id");
    int c_region = table::col_index(cities, "region");
    for (int r : table::live_rows(cities)) {
        const std::string& name = table::get_text(cities, r, c_region);
        for (int i = 0; i < nr; ++i) {
            if (regions[i] == name) {
                city_region[table::get_int(cities, r, c_id)] = i;
            }
        }
    }

    // customer id -> region number, and customers per region
    std::unordered_map<std::int64_t, int> cust_region;
    std::vector<int> counts(nr, 0);
    int k_id = table::col_index(customers, "id");
    int k_city = table::col_index(customers, "city");
    for (int r : table::live_rows(customers)) {
        std::int64_t city = table::get_int(customers, r, k_city);
        auto it = city_region.find(city);
        if (it != city_region.end()) {
            int reg = it->second;
            cust_region[table::get_int(customers, r, k_id)] = reg;
            counts[reg] += 1;
        }
    }

    // product id -> price
    std::unordered_map<std::int64_t, std::int64_t> price;
    int p_id = table::col_index(products, "id");
    int p_price = table::col_index(products, "price");
    for (int r : table::live_rows(products)) {
        price[table::get_int(products, r, p_id)] = table::get_int(products, r, p_price);
    }

    std::vector<std::int64_t> revenue(nr, 0);
    int o_cust = table::col_index(orders, "cust");
    int o_product = table::col_index(orders, "product");
    int o_qty = table::col_index(orders, "qty");
    int o_status = table::col_index(orders, "status");
    for (int r : table::live_rows(orders)) {
        if (table::get_text(orders, r, o_status) == "returned") {
            continue;
        }
        std::int64_t cust = table::get_int(orders, r, o_cust);
        std::int64_t product = table::get_int(orders, r, o_product);
        auto ci = cust_region.find(cust);
        auto pi = price.find(product);
        if (ci != cust_region.end() && pi != price.end()) {
            revenue[ci->second] += pi->second * table::get_int(orders, r, o_qty);
        }
    }

    std::vector<std::string> lines{"== report"};
    for (int i = 0; i < nr; ++i) {
        lines.push_back(regions[i] + ": customers=" + std::to_string(counts[i]) + " revenue=" + dollars(revenue[i]));
    }
    return lines;
}

}  // namespace report
