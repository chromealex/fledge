#include "table.hpp"

namespace table {

namespace {

const std::vector<int> kNoRows;

// first position in the ascending list whose value is >= row
int lower_bound_row(const std::vector<int>& list, int row) {
    int lo = 0;
    int hi = static_cast<int>(list.size());
    while (lo < hi) {
        int mid = (lo + hi) / 2;
        if (list[mid] < row) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    return lo;
}

void insert_sorted(std::vector<int>& list, int row) {
    int n = static_cast<int>(list.size());
    if (n == 0 || list[n - 1] < row) {
        list.push_back(row);
        return;
    }
    int at = lower_bound_row(list, row);
    list.push_back(list[n - 1]);
    int i = n - 1;
    while (i > at) {
        list[i] = list[i - 1];
        i -= 1;
    }
    list[at] = row;
}

// removes row from the list; returns the new length
int remove_sorted(std::vector<int>& list, int row) {
    int at = lower_bound_row(list, row);
    int n = static_cast<int>(list.size());
    if (at >= n || list[at] != row) {
        return n;
    }
    for (int i = at; i < n - 1; ++i) {
        list[i] = list[i + 1];
    }
    list.pop_back();
    return static_cast<int>(list.size());
}

void index_add(const Table& t, Index& ix, int row) {
    const Column& c = t.cols[ix.col];
    if (ix.is_text) {
        const std::string& k = c.texts[row];
        auto it = ix.by_text.find(k);
        if (it != ix.by_text.end()) {
            insert_sorted(it->second, row);
        } else {
            ix.by_text.emplace(k, std::vector<int>{row});
        }
    } else {
        std::int64_t k = c.ints[row];
        auto it = ix.by_int.find(k);
        if (it != ix.by_int.end()) {
            insert_sorted(it->second, row);
        } else {
            ix.by_int.emplace(k, std::vector<int>{row});
        }
    }
}

void index_remove(const Table& t, Index& ix, int row) {
    const Column& c = t.cols[ix.col];
    if (ix.is_text) {
        auto it = ix.by_text.find(c.texts[row]);
        if (it != ix.by_text.end() && remove_sorted(it->second, row) == 0) {
            ix.by_text.erase(it);
        }
    } else {
        auto it = ix.by_int.find(c.ints[row]);
        if (it != ix.by_int.end() && remove_sorted(it->second, row) == 0) {
            ix.by_int.erase(it);
        }
    }
}

}  // namespace

Db new_db() {
    return Db{};
}

TablePtr new_table(const std::string& name) {
    auto t = std::make_shared<Table>();
    t->name = name;
    return t;
}

void add_column(Table& t, const std::string& name, bool is_text) {
    Column c;
    c.name = name;
    c.is_text = is_text;
    t.cols.push_back(std::move(c));
}

// position of a table in the database, or -1
int find_table(const Db& db, const std::string& name) {
    for (int i = 0; i < static_cast<int>(db.tables.size()); ++i) {
        if (db.tables[i]->name == name) {
            return i;
        }
    }
    return -1;
}

// position of a column, or -1
int col_index(const Table& t, const std::string& name) {
    for (int i = 0; i < static_cast<int>(t.cols.size()); ++i) {
        if (t.cols[i].name == name) {
            return i;
        }
    }
    return -1;
}

int row_count(const Table& t) {
    return static_cast<int>(t.dead.size());
}

bool is_live(const Table& t, int row) {
    return !t.dead[row];
}

std::int64_t get_int(const Table& t, int row, int col) {
    return t.cols[col].ints[row];
}

const std::string& get_text(const Table& t, int row, int col) {
    return t.cols[col].texts[row];
}

// all live row numbers, ascending
std::vector<int> live_rows(const Table& t) {
    std::vector<int> rows;
    for (int r = 0; r < static_cast<int>(t.dead.size()); ++r) {
        if (!t.dead[r]) {
            rows.push_back(r);
        }
    }
    return rows;
}

// Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
int add_row(Table& t, const std::vector<std::int64_t>& ints, const std::vector<std::string>& texts) {
    int row = static_cast<int>(t.dead.size());
    for (std::size_t i = 0; i < t.cols.size(); ++i) {
        Column& c = t.cols[i];
        if (c.is_text) {
            c.texts.push_back(texts[i]);
        } else {
            c.ints.push_back(ints[i]);
        }
    }
    t.dead.push_back(false);
    t.live += 1;
    for (Index& ix : t.indexes) {
        index_add(t, ix, row);
    }
    return row;
}

// position of the index on a column in t.indexes, or -1
int find_index(const Table& t, int col) {
    for (int i = 0; i < static_cast<int>(t.indexes.size()); ++i) {
        if (t.indexes[i].col == col) {
            return i;
        }
    }
    return -1;
}

// An index over the live rows of a column. Also used as the temporary hash table of a join.
Index build_index(const Table& t, int col) {
    Index ix;
    ix.col = col;
    ix.is_text = t.cols[col].is_text;
    for (int r = 0; r < static_cast<int>(t.dead.size()); ++r) {
        if (!t.dead[r]) {
            index_add(t, ix, r);
        }
    }
    return ix;
}

// Creates an index on a column; false if the column already has one.
bool create_index(Table& t, int col) {
    if (find_index(t, col) >= 0) {
        return false;
    }
    t.indexes.push_back(build_index(t, col));
    return true;
}

// The rows of an integer key; an empty list if there are none.
const std::vector<int>& rows_of_int(const Index& ix, std::int64_t key) {
    auto it = ix.by_int.find(key);
    if (it != ix.by_int.end()) {
        return it->second;
    }
    return kNoRows;
}

const std::vector<int>& rows_of_text(const Index& ix, const std::string& key) {
    auto it = ix.by_text.find(key);
    if (it != ix.by_text.end()) {
        return it->second;
    }
    return kNoRows;
}

void set_int(Table& t, int row, int col, std::int64_t v) {
    if (t.cols[col].ints[row] == v) {
        return;
    }
    int at = find_index(t, col);
    if (at >= 0) {
        index_remove(t, t.indexes[at], row);
    }
    t.cols[col].ints[row] = v;
    if (at >= 0) {
        index_add(t, t.indexes[at], row);
    }
}

void set_text(Table& t, int row, int col, const std::string& v) {
    if (t.cols[col].texts[row] == v) {
        return;
    }
    int at = find_index(t, col);
    if (at >= 0) {
        index_remove(t, t.indexes[at], row);
    }
    t.cols[col].texts[row] = v;
    if (at >= 0) {
        index_add(t, t.indexes[at], row);
    }
}

// Marks a row dead and takes it out of every index.
void delete_row(Table& t, int row) {
    if (t.dead[row]) {
        return;
    }
    for (Index& ix : t.indexes) {
        index_remove(t, ix, row);
    }
    t.dead[row] = true;
    t.live -= 1;
}

}  // namespace table
