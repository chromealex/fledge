// Syntax tree of the statements.
#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace ast {

// operators of Unary and Binary nodes
constexpr int OP_ADD = 1;
constexpr int OP_SUB = 2;
constexpr int OP_MUL = 3;
constexpr int OP_DIV = 4;
constexpr int OP_MOD = 5;
constexpr int OP_EQ = 6;
constexpr int OP_NE = 7;
constexpr int OP_LT = 8;
constexpr int OP_LE = 9;
constexpr int OP_GT = 10;
constexpr int OP_GE = 11;
constexpr int OP_AND = 12;
constexpr int OP_OR = 13;
constexpr int OP_CONTAINS = 14;
constexpr int OP_STARTS = 15;
constexpr int OP_NEG = 16;
constexpr int OP_NOT = 17;

// aggregate functions
constexpr int AGG_COUNT = 1;
constexpr int AGG_SUM = 2;
constexpr int AGG_MIN = 3;
constexpr int AGG_MAX = 4;
constexpr int AGG_AVG = 5;

enum class ExprKind { Num, Str, Col, Unary, Binary, Agg, CountStar };

struct Expr;
using ExprPtr = std::shared_ptr<const Expr>;

// An expression with the byte range of its source text.
struct Node {
    ExprPtr e;
    int start = 0;
    int end = 0;
};

struct Expr {
    ExprKind kind = ExprKind::Num;
    std::int64_t num = 0;  // Num
    std::string text;      // Str: the text; Col: the table ("" when not given)
    std::string col;       // Col: the column
    int op = 0;            // Unary, Binary: operator; Agg: function
    Node a;                // Unary, Binary, Agg
    Node b;                // Binary
};

ExprPtr make_num(std::int64_t v);
ExprPtr make_str(const std::string& s);
ExprPtr make_col(const std::string& table, const std::string& col);
ExprPtr make_unary(int op, const Node& a);
ExprPtr make_binary(int op, const Node& a, const Node& b);
ExprPtr make_agg(int func, const Node& a);
ExprPtr make_count_star();

struct Item {
    Node expr;
    std::string alias;  // "" when there is none
    std::string text;   // source text of the item, without the alias
};

struct Join {
    std::string table;
    Node cond;  // Binary(OP_EQ, Col, Col)
};

struct OrderItem {
    std::string name;  // output column name, or "" when given by position
    std::int64_t position = 0;
    bool desc = false;
};

struct Select {
    bool star = false;
    std::vector<Item> items;
    std::string table;
    std::vector<Join> joins;
    bool has_where = false;
    Node cond;
    std::vector<Node> group;  // Col nodes
    std::vector<OrderItem> order;
    bool has_limit = false;
    std::int64_t limit = 0;
};

struct Assign {
    std::string col;
    Node expr;
};

struct Insert {
    std::string table;
    std::vector<Node> values;  // Num or Str
};

struct Update {
    std::string table;
    std::vector<Assign> sets;
    bool has_where = false;
    Node cond;
};

struct Delete {
    std::string table;
    bool has_where = false;
    Node cond;
};

struct CreateIndex {
    std::string table;
    std::string col;
};

enum class StmtKind { SelectStmt, ExplainStmt, InsertStmt, UpdateStmt, DeleteStmt, IndexStmt, NoStmt };

// A statement: kind tells which of the members holds it.
struct Stmt {
    StmtKind kind = StmtKind::NoStmt;
    Select select;  // SelectStmt, ExplainStmt
    Insert insert;
    Update update;
    Delete del;
    CreateIndex index;
};

Node node(const ExprPtr& e, int start, int end);
Node empty_node();
Select new_select();
std::string op_name(int op);
std::string agg_name(int f);
std::string show(const Node& n);

}  // namespace ast
