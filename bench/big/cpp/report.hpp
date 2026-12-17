// Text output: result tables and the final region report.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include "exec.hpp"
#include "table.hpp"

namespace report {

constexpr int MAX_SHOWN = 20;

std::string pad_right(const std::string& s, int w);
std::string pad_left(const std::string& s, int w);
std::vector<std::string> format_result(const exec::Result& res);
std::string dollars(std::int64_t cents);
std::vector<std::string> region_report(const table::Db& db);

}  // namespace report
