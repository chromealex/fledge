// After the first error the parser sees only the end token, so every loop stops quickly.
#include "parser.hpp"

#include <algorithm>
#include <vector>

#include "lexer.hpp"

namespace parser {

namespace {

using lexer::Tok;
using lexer::Token;

struct Parser {
    std::string src;
    std::vector<Token> toks;
    int pos = 0;
    std::string err;
};

const Token& peek(const Parser& p) {
    if (!p.err.empty()) {
        return p.toks.back();
    }
    return p.toks[p.pos];
}

// records "unexpected TOKEN at N" for the current token, unless there is an error already
void fail(Parser& p) {
    if (p.err.empty()) {
        const Token& t = p.toks[p.pos];
        p.err = "unexpected " + t.text + " at " + std::to_string(t.pos);
    }
}

const Token& advance(Parser& p) {
    const Token& t = peek(p);
    if (p.err.empty() && t.kind != Tok::TEnd) {
        p.pos += 1;
    }
    return t;
}

// end of the last token taken
int last_end(const Parser& p) {
    if (p.pos == 0) {
        return 0;
    }
    return p.toks[p.pos - 1].end;
}

bool is_kw(const Parser& p, const char* w) {
    const Token& t = peek(p);
    return t.kind == Tok::TKeyword && t.word == w;
}

bool is_sym(const Parser& p, const char* s) {
    const Token& t = peek(p);
    return t.kind == Tok::TSym && t.text == s;
}

bool accept_kw(Parser& p, const char* w) {
    if (is_kw(p, w)) {
        advance(p);
        return true;
    }
    return false;
}

bool accept_sym(Parser& p, const char* s) {
    if (is_sym(p, s)) {
        advance(p);
        return true;
    }
    return false;
}

void expect_kw(Parser& p, const char* w) {
    if (!accept_kw(p, w)) {
        fail(p);
    }
}

void expect_sym(Parser& p, const char* s) {
    if (!accept_sym(p, s)) {
        fail(p);
    }
}

std::string expect_ident(Parser& p) {
    const Token& t = peek(p);
    if (t.kind == Tok::TIdent) {
        advance(p);
        return t.text;
    }
    fail(p);
    return "";
}

std::int64_t expect_int(Parser& p) {
    const Token& t = peek(p);
    if (t.kind == Tok::TNum) {
        advance(p);
        return t.num;
    }
    fail(p);
    return 0;
}

// ---- expressions ----

ast::Node and_expr(Parser& p);
ast::Node not_expr(Parser& p);
ast::Node cmp(Parser& p);
ast::Node sum(Parser& p);
ast::Node prod(Parser& p);
ast::Node unary(Parser& p);
ast::Node atom(Parser& p);

// expr := and {OR and}
ast::Node expr(Parser& p) {
    ast::Node left = and_expr(p);
    while (accept_kw(p, "OR")) {
        ast::Node right = and_expr(p);
        left = ast::node(ast::make_binary(ast::OP_OR, left, right), left.start, right.end);
    }
    return left;
}

// and := not {AND not}
ast::Node and_expr(Parser& p) {
    ast::Node left = not_expr(p);
    while (accept_kw(p, "AND")) {
        ast::Node right = not_expr(p);
        left = ast::node(ast::make_binary(ast::OP_AND, left, right), left.start, right.end);
    }
    return left;
}

// not := NOT not | cmp
ast::Node not_expr(Parser& p) {
    int start = peek(p).pos;
    if (accept_kw(p, "NOT")) {
        ast::Node inner = not_expr(p);
        return ast::node(ast::make_unary(ast::OP_NOT, inner), start, inner.end);
    }
    return cmp(p);
}

// the comparison operator at the current token, or 0
int cmp_op(const Parser& p) {
    const Token& t = peek(p);
    if (t.kind == Tok::TKeyword) {
        if (t.word == "CONTAINS") {
            return ast::OP_CONTAINS;
        }
        if (t.word == "STARTS") {
            return ast::OP_STARTS;
        }
        return 0;
    }
    if (t.kind != Tok::TSym) {
        return 0;
    }
    if (t.text == "=") return ast::OP_EQ;
    if (t.text == "!=") return ast::OP_NE;
    if (t.text == "<") return ast::OP_LT;
    if (t.text == "<=") return ast::OP_LE;
    if (t.text == ">") return ast::OP_GT;
    if (t.text == ">=") return ast::OP_GE;
    return 0;
}

// cmp := sum [op sum]
ast::Node cmp(Parser& p) {
    ast::Node left = sum(p);
    int op = cmp_op(p);
    if (op == 0) {
        return left;
    }
    advance(p);
    ast::Node right = sum(p);
    return ast::node(ast::make_binary(op, left, right), left.start, right.end);
}

// sum := prod {(+|-) prod}
ast::Node sum(Parser& p) {
    ast::Node left = prod(p);
    while (true) {
        int op = 0;
        if (is_sym(p, "+")) {
            op = ast::OP_ADD;
        } else if (is_sym(p, "-")) {
            op = ast::OP_SUB;
        } else {
            break;
        }
        advance(p);
        ast::Node right = prod(p);
        left = ast::node(ast::make_binary(op, left, right), left.start, right.end);
    }
    return left;
}

// prod := unary {(*|/|%) unary}
ast::Node prod(Parser& p) {
    ast::Node left = unary(p);
    while (true) {
        int op = 0;
        if (is_sym(p, "*")) {
            op = ast::OP_MUL;
        } else if (is_sym(p, "/")) {
            op = ast::OP_DIV;
        } else if (is_sym(p, "%")) {
            op = ast::OP_MOD;
        } else {
            break;
        }
        advance(p);
        ast::Node right = unary(p);
        left = ast::node(ast::make_binary(op, left, right), left.start, right.end);
    }
    return left;
}

// unary := - unary | atom
ast::Node unary(Parser& p) {
    int start = peek(p).pos;
    if (accept_sym(p, "-")) {
        ast::Node inner = unary(p);
        return ast::node(ast::make_unary(ast::OP_NEG, inner), start, inner.end);
    }
    return atom(p);
}

int agg_func(const std::string& w) {
    if (w == "COUNT") return ast::AGG_COUNT;
    if (w == "SUM") return ast::AGG_SUM;
    if (w == "MIN") return ast::AGG_MIN;
    if (w == "MAX") return ast::AGG_MAX;
    if (w == "AVG") return ast::AGG_AVG;
    return 0;
}

// colref := ident [. ident]
ast::Node colref(Parser& p) {
    int start = peek(p).pos;
    std::string first = expect_ident(p);
    if (accept_sym(p, ".")) {
        std::string second = expect_ident(p);
        return ast::node(ast::make_col(first, second), start, last_end(p));
    }
    return ast::node(ast::make_col("", first), start, last_end(p));
}

// atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
ast::Node atom(Parser& p) {
    const Token& t = peek(p);
    if (t.kind == Tok::TNum) {
        advance(p);
        return ast::node(ast::make_num(t.num), t.pos, t.end);
    }
    if (t.kind == Tok::TStr) {
        advance(p);
        return ast::node(ast::make_str(t.word), t.pos, t.end);
    }
    if (t.kind == Tok::TIdent) {
        return colref(p);
    }
    if (t.kind == Tok::TKeyword && agg_func(t.word) != 0) {
        int f = agg_func(t.word);
        advance(p);
        expect_sym(p, "(");
        if (f == ast::AGG_COUNT && accept_sym(p, "*")) {
            expect_sym(p, ")");
            return ast::node(ast::make_count_star(), t.pos, last_end(p));
        }
        ast::Node arg = expr(p);
        expect_sym(p, ")");
        return ast::node(ast::make_agg(f, arg), t.pos, last_end(p));
    }
    if (accept_sym(p, "(")) {
        ast::Node inner = expr(p);
        expect_sym(p, ")");
        return ast::node(inner.e, t.pos, last_end(p));
    }
    fail(p);
    return ast::empty_node();
}

// ---- statements ----

ast::Item item(Parser& p) {
    int start = peek(p).pos;
    ast::Node e = expr(p);
    int end = std::max(start, last_end(p));
    std::string text = p.src.substr(start, end - start);
    std::string alias;
    if (accept_kw(p, "AS")) {
        alias = expect_ident(p);
    }
    return ast::Item{e, alias, text};
}

// oitem := (ident | ident.ident | int) [ASC | DESC]
ast::OrderItem order_item(Parser& p) {
    ast::OrderItem o;
    if (peek(p).kind == Tok::TNum) {
        o.position = expect_int(p);
    } else {
        o.name = expect_ident(p);
        if (accept_sym(p, ".")) {
            o.name = o.name + "." + expect_ident(p);
        }
    }
    if (accept_kw(p, "DESC")) {
        o.desc = true;
    } else {
        accept_kw(p, "ASC");
    }
    return o;
}

ast::Select select(Parser& p) {
    ast::Select s = ast::new_select();
    expect_kw(p, "SELECT");
    if (accept_sym(p, "*")) {
        s.star = true;
    } else {
        s.items.push_back(item(p));
        while (accept_sym(p, ",")) {
            s.items.push_back(item(p));
        }
    }
    expect_kw(p, "FROM");
    s.table = expect_ident(p);
    while (accept_kw(p, "JOIN")) {
        std::string name = expect_ident(p);
        expect_kw(p, "ON");
        ast::Node left = colref(p);
        expect_sym(p, "=");
        ast::Node right = colref(p);
        ast::Node cond = ast::node(ast::make_binary(ast::OP_EQ, left, right), left.start, right.end);
        s.joins.push_back(ast::Join{name, cond});
    }
    if (accept_kw(p, "WHERE")) {
        s.has_where = true;
        s.cond = expr(p);
    }
    if (accept_kw(p, "GROUP")) {
        expect_kw(p, "BY");
        s.group.push_back(colref(p));
        while (accept_sym(p, ",")) {
            s.group.push_back(colref(p));
        }
    }
    if (accept_kw(p, "ORDER")) {
        expect_kw(p, "BY");
        s.order.push_back(order_item(p));
        while (accept_sym(p, ",")) {
            s.order.push_back(order_item(p));
        }
    }
    if (accept_kw(p, "LIMIT")) {
        s.has_limit = true;
        s.limit = expect_int(p);
    }
    return s;
}

// literal := int | -int | 'text'
ast::Node literal(Parser& p) {
    const Token& t = peek(p);
    if (t.kind == Tok::TStr) {
        advance(p);
        return ast::node(ast::make_str(t.word), t.pos, t.end);
    }
    bool neg = false;
    if (accept_sym(p, "-")) {
        neg = true;
    }
    std::int64_t v = expect_int(p);
    if (neg) {
        return ast::node(ast::make_num(-v), t.pos, last_end(p));
    }
    return ast::node(ast::make_num(v), t.pos, last_end(p));
}

ast::Insert insert(Parser& p) {
    expect_kw(p, "INSERT");
    expect_kw(p, "INTO");
    std::string name = expect_ident(p);
    expect_kw(p, "VALUES");
    expect_sym(p, "(");
    std::vector<ast::Node> values{literal(p)};
    while (accept_sym(p, ",")) {
        values.push_back(literal(p));
    }
    expect_sym(p, ")");
    return ast::Insert{name, values};
}

ast::Assign assign(Parser& p) {
    std::string col = expect_ident(p);
    expect_sym(p, "=");
    return ast::Assign{col, expr(p)};
}

ast::Update update(Parser& p) {
    expect_kw(p, "UPDATE");
    std::string name = expect_ident(p);
    expect_kw(p, "SET");
    std::vector<ast::Assign> sets{assign(p)};
    while (accept_sym(p, ",")) {
        sets.push_back(assign(p));
    }
    ast::Update u{name, sets, false, ast::empty_node()};
    if (accept_kw(p, "WHERE")) {
        u.has_where = true;
        u.cond = expr(p);
    }
    return u;
}

ast::Delete delete_stmt(Parser& p) {
    expect_kw(p, "DELETE");
    expect_kw(p, "FROM");
    std::string name = expect_ident(p);
    ast::Delete d{name, false, ast::empty_node()};
    if (accept_kw(p, "WHERE")) {
        d.has_where = true;
        d.cond = expr(p);
    }
    return d;
}

ast::CreateIndex create_index(Parser& p) {
    expect_kw(p, "CREATE");
    expect_kw(p, "INDEX");
    expect_kw(p, "ON");
    std::string name = expect_ident(p);
    expect_sym(p, "(");
    std::string col = expect_ident(p);
    expect_sym(p, ")");
    return ast::CreateIndex{name, col};
}

}  // namespace

// Parses one statement. An optional ";" may end it; nothing may follow.
Parsed parse(const std::string& src) {
    Parser p{src, lexer::tokenize(src), 0, ""};
    ast::Stmt stmt;
    if (is_kw(p, "SELECT")) {
        stmt.kind = ast::StmtKind::SelectStmt;
        stmt.select = select(p);
    } else if (accept_kw(p, "EXPLAIN")) {
        stmt.kind = ast::StmtKind::ExplainStmt;
        stmt.select = select(p);
    } else if (is_kw(p, "INSERT")) {
        stmt.kind = ast::StmtKind::InsertStmt;
        stmt.insert = insert(p);
    } else if (is_kw(p, "UPDATE")) {
        stmt.kind = ast::StmtKind::UpdateStmt;
        stmt.update = update(p);
    } else if (is_kw(p, "DELETE")) {
        stmt.kind = ast::StmtKind::DeleteStmt;
        stmt.del = delete_stmt(p);
    } else if (is_kw(p, "CREATE")) {
        stmt.kind = ast::StmtKind::IndexStmt;
        stmt.index = create_index(p);
    } else {
        fail(p);
    }
    accept_sym(p, ";");
    if (peek(p).kind != Tok::TEnd) {
        fail(p);
    }
    return Parsed{stmt, p.err};
}

}  // namespace parser
