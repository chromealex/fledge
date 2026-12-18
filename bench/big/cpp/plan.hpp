// Binds names of a statement to tables and columns, checks types and picks the access path.
#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

#include "ast.hpp"
#include "table.hpp"

namespace plan {

enum class CodeKind {
    IntLit,
    TextLit,
    IntCol,    // slot of the table in the query, column
    TextCol,
    AggVal,    // value of the aggregate with this number in the current group
    Neg,
    Not,
    And,
    Or,
    Arith,     // ast::OP_ADD .. ast::OP_MOD
    CmpInt,    // ast::OP_EQ .. ast::OP_GE
    CmpText,
    Contains,
    Starts,
};

struct Code;
using CodePtr = std::shared_ptr<const Code>;

// An expression with columns resolved and types checked.
struct Code {
    CodeKind kind = CodeKind::IntLit;
    std::int64_t num = 0;  // IntLit
    std::string text;      // TextLit
    int slot = 0;          // IntCol, TextCol
    int col = 0;           // IntCol, TextCol
    int agg = 0;           // AggVal
    int op = 0;            // Arith, CmpInt, CmpText
    CodePtr a;
    CodePtr b;
};

struct Bound {
    CodePtr code;
    bool is_text = false;
};

struct AggSpec {
    int func = 0;  // ast::AGG_*
    CodePtr arg;   // not used by COUNT
};

// where the rows of the first table come from
struct Access {
    bool use_index = false;
    int index = -1;  // position in the table's indexes
    int col = -1;
    bool is_text = false;
    std::int64_t key_int = 0;
    std::string key_text;
};

struct JoinPlan {
    int slot = 0;        // slot of the joined table
    int col = 0;         // its ON column
    int other_slot = 0;  // the earlier table of the ON condition
    int other_col = 0;
    bool is_text = false;
    int index = -1;      // index of the joined table on col, or -1 for a temporary hash table
};

struct OutCol {
    std::string name;
    CodePtr code;
    bool is_text = false;
};

struct SortKey {
    int col = 0;  // output column
    bool desc = false;
};

struct Query {
    std::string err;
    std::vector<table::TablePtr> tables;  // FROM table, then the joined ones (the slots)
    std::vector<std::string> names;
    Access access;
    std::vector<JoinPlan> joins;
    bool has_filter = false;
    CodePtr filter;
    std::vector<CodePtr> group;
    std::vector<bool> group_text;
    bool grouped = false;          // GROUP BY or aggregates: output rows are groups
    std::vector<AggSpec> aggs;
    std::vector<OutCol> outs;      // output columns; for UPDATE the new values
    std::vector<int> set_cols;     // UPDATE: the column each of outs goes to
    std::vector<SortKey> keys;
    bool has_limit = false;
    std::int64_t limit = 0;
};

struct Binder {
    std::string src;
    std::vector<table::TablePtr> tables;
    std::vector<std::string> names;
    int visible = 0;  // only the first slots can be named (ON conditions)
    bool aggs_ok = false;
    bool in_agg = false;
    std::vector<AggSpec> aggs;
    std::string err;
};

struct ColPos {
    bool ok = false;
    int slot = -1;
    int col = -1;
    bool is_text = false;
};

Bound bind(Binder& b, const ast::Node& n);
Query plan_select(const table::Db& db, const ast::Select& s, const std::string& src);
Query plan_update(const table::Db& db, const ast::Update& u, const std::string& src);
Query plan_delete(const table::Db& db, const ast::Delete& d, const std::string& src);
std::vector<std::string> explain(const Query& q);

}  // namespace plan
