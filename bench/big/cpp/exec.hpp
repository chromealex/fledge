// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include "plan.hpp"
#include "table.hpp"

namespace exec {

// The result of one statement.
struct Result {
    std::string err;          // "" when the statement worked
    bool is_table = false;    // SELECT: names, columns and order are set; else lines
    std::vector<std::string> lines;
    std::vector<std::string> names;
    std::vector<bool> is_text;
    std::vector<std::vector<std::int64_t>> ints;  // per output column, used for integer columns
    std::vector<std::vector<std::string>> texts;  // per output column, used for text columns
    std::vector<int> order;   // the rows of the result, after ORDER BY and LIMIT
};

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
struct Ctx {
    const std::vector<table::TablePtr>& tables;
    const std::vector<int>& rows;  // combinations, one row number per table, one after the other
    int base;                      // where the current combination starts in rows; -1 for none
    std::vector<std::int64_t> aggs;
    int agg_base;
};

int row_count(const Result& r);
std::int64_t eval_int(const plan::Code& c, const Ctx& x);
const std::string& eval_text(const plan::Code& c, const Ctx& x);
Result run_select(const plan::Query& q);
Result execute(table::Db& db, const std::string& src);

}  // namespace exec
