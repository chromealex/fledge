// Tables stored column by column, with indexes from a key to the ascending rows that hold it.
#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

namespace table {

struct Column {
    std::string name;
    bool is_text = false;
    std::vector<std::int64_t> ints;  // used when the column holds integers
    std::vector<std::string> texts;  // used when it holds text
};

// An index maps a key to the ascending list of live rows with that key.
struct Index {
    int col = 0;
    bool is_text = false;
    std::unordered_map<std::int64_t, std::vector<int>> by_int;
    std::unordered_map<std::string, std::vector<int>> by_text;
};

struct Table {
    std::string name;
    std::vector<Column> cols;
    std::vector<bool> dead;  // one flag per row number
    int live = 0;            // number of rows that are not dead
    std::vector<Index> indexes;
};

using TablePtr = std::shared_ptr<Table>;

struct Db {
    std::vector<TablePtr> tables;
};

Db new_db();
TablePtr new_table(const std::string& name);
void add_column(Table& t, const std::string& name, bool is_text);
int find_table(const Db& db, const std::string& name);
int col_index(const Table& t, const std::string& name);
int row_count(const Table& t);
bool is_live(const Table& t, int row);
std::int64_t get_int(const Table& t, int row, int col);
const std::string& get_text(const Table& t, int row, int col);
std::vector<int> live_rows(const Table& t);
int add_row(Table& t, const std::vector<std::int64_t>& ints, const std::vector<std::string>& texts);
int find_index(const Table& t, int col);
Index build_index(const Table& t, int col);
bool create_index(Table& t, int col);
const std::vector<int>& rows_of_int(const Index& ix, std::int64_t key);
const std::vector<int>& rows_of_text(const Index& ix, const std::string& key);
void set_int(Table& t, int row, int col, std::int64_t v);
void set_text(Table& t, int row, int col, const std::string& v);
void delete_row(Table& t, int row);

}  // namespace table
