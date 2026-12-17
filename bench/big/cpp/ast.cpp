#include "ast.hpp"

namespace ast {

ExprPtr make_num(std::int64_t v) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Num;
    e->num = v;
    return e;
}

ExprPtr make_str(const std::string& s) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Str;
    e->text = s;
    return e;
}

ExprPtr make_col(const std::string& table, const std::string& col) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Col;
    e->text = table;
    e->col = col;
    return e;
}

ExprPtr make_unary(int op, const Node& a) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Unary;
    e->op = op;
    e->a = a;
    return e;
}

ExprPtr make_binary(int op, const Node& a, const Node& b) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Binary;
    e->op = op;
    e->a = a;
    e->b = b;
    return e;
}

ExprPtr make_agg(int func, const Node& a) {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::Agg;
    e->op = func;
    e->a = a;
    return e;
}

ExprPtr make_count_star() {
    auto e = std::make_shared<Expr>();
    e->kind = ExprKind::CountStar;
    return e;
}

Node node(const ExprPtr& e, int start, int end) {
    return Node{e, start, end};
}

// a placeholder for missing parts
Node empty_node() {
    return Node{make_num(0), 0, 0};
}

Select new_select() {
    Select s;
    s.cond = empty_node();
    return s;
}

std::string op_name(int op) {
    switch (op) {
        case OP_ADD: return "+";
        case OP_SUB: return "-";
        case OP_MUL: return "*";
        case OP_DIV: return "/";
        case OP_MOD: return "%";
        case OP_EQ: return "=";
        case OP_NE: return "!=";
        case OP_LT: return "<";
        case OP_LE: return "<=";
        case OP_GT: return ">";
        case OP_GE: return ">=";
        case OP_AND: return "AND";
        case OP_OR: return "OR";
        case OP_CONTAINS: return "CONTAINS";
        case OP_STARTS: return "STARTS";
        case OP_NEG: return "-";
        case OP_NOT: return "NOT";
        default: return "?";
    }
}

std::string agg_name(int f) {
    switch (f) {
        case AGG_COUNT: return "COUNT";
        case AGG_SUM: return "SUM";
        case AGG_MIN: return "MIN";
        case AGG_MAX: return "MAX";
        default: return "AVG";
    }
}

// The tree as text with full parentheses, for tests.
std::string show(const Node& n) {
    const Expr& e = *n.e;
    switch (e.kind) {
        case ExprKind::Num: return std::to_string(e.num);
        case ExprKind::Str: return "'" + e.text + "'";
        case ExprKind::Col:
            if (e.text.empty()) {
                return e.col;
            }
            return e.text + "." + e.col;
        case ExprKind::Unary: return "(" + op_name(e.op) + " " + show(e.a) + ")";
        case ExprKind::Binary: return "(" + show(e.a) + " " + op_name(e.op) + " " + show(e.b) + ")";
        case ExprKind::Agg: return agg_name(e.op) + "(" + show(e.a) + ")";
        case ExprKind::CountStar: return "COUNT(*)";
    }
    return "";
}

}  // namespace ast
