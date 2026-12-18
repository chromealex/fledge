#include "exec.hpp"

#include <algorithm>
#include <numeric>
#include <unordered_map>

#include "ast.hpp"
#include "parser.hpp"

namespace exec {

namespace {

const std::string kEmpty;

Result error(const std::string& msg) {
    Result r;
    r.err = msg;
    return r;
}

Result message(const std::string& line) {
    Result r;
    r.lines.push_back(line);
    return r;
}

// ---- expressions ----

std::int64_t flag(bool b) {
    return b ? 1 : 0;
}

std::int64_t arith(int op, std::int64_t a, std::int64_t b) {
    switch (op) {
        case ast::OP_ADD: return a + b;
        case ast::OP_SUB: return a - b;
        case ast::OP_MUL: return a * b;
        case ast::OP_DIV:
            if (b == 0) {
                return 0;
            }
            return a / b;
        default:
            if (b == 0) {
                return 0;
            }
            return a % b;
    }
}

// -1, 0 or 1
int compare_long(std::int64_t a, std::int64_t b) {
    if (a < b) {
        return -1;
    }
    if (a > b) {
        return 1;
    }
    return 0;
}

int compare_text(const std::string& a, const std::string& b) {
    int c = a.compare(b);
    if (c < 0) {
        return -1;
    }
    if (c > 0) {
        return 1;
    }
    return 0;
}

std::int64_t test(int op, int c) {
    switch (op) {
        case ast::OP_EQ: return flag(c == 0);
        case ast::OP_NE: return flag(c != 0);
        case ast::OP_LT: return flag(c < 0);
        case ast::OP_LE: return flag(c <= 0);
        case ast::OP_GT: return flag(c > 0);
        default: return flag(c >= 0);
    }
}

bool contains(const std::string& s, const std::string& part) {
    return s.find(part) != std::string::npos;
}

bool starts_with(const std::string& s, const std::string& prefix) {
    return s.compare(0, prefix.size(), prefix) == 0;
}

}  // namespace

int row_count(const Result& r) {
    return static_cast<int>(r.order.size());
}

std::int64_t eval_int(const plan::Code& c, const Ctx& x) {
    using plan::CodeKind;
    switch (c.kind) {
        case CodeKind::IntLit:
            return c.num;
        case CodeKind::IntCol:
            if (x.base < 0) {
                return 0;
            }
            return x.tables[c.slot]->cols[c.col].ints[x.rows[x.base + c.slot]];
        case CodeKind::AggVal:
            return x.aggs[x.agg_base + c.agg];
        case CodeKind::Neg:
            return -eval_int(*c.a, x);
        case CodeKind::Not:
            return flag(eval_int(*c.a, x) == 0);
        case CodeKind::And:
            return flag(eval_int(*c.a, x) != 0 && eval_int(*c.b, x) != 0);
        case CodeKind::Or:
            return flag(eval_int(*c.a, x) != 0 || eval_int(*c.b, x) != 0);
        case CodeKind::Arith:
            return arith(c.op, eval_int(*c.a, x), eval_int(*c.b, x));
        case CodeKind::CmpInt:
            return test(c.op, compare_long(eval_int(*c.a, x), eval_int(*c.b, x)));
        case CodeKind::CmpText:
            return test(c.op, compare_text(eval_text(*c.a, x), eval_text(*c.b, x)));
        case CodeKind::Contains:
            return flag(contains(eval_text(*c.a, x), eval_text(*c.b, x)));
        case CodeKind::Starts:
            return flag(starts_with(eval_text(*c.a, x), eval_text(*c.b, x)));
        default:
            return 0;
    }
}

const std::string& eval_text(const plan::Code& c, const Ctx& x) {
    switch (c.kind) {
        case plan::CodeKind::TextLit:
            return c.text;
        case plan::CodeKind::TextCol:
            if (x.base < 0) {
                return kEmpty;
            }
            return x.tables[c.slot]->cols[c.col].texts[x.rows[x.base + c.slot]];
        default:
            return kEmpty;
    }
}

namespace {

// ---- rows ----

// rows of the first table: the rows of the chosen index key, or all live rows
std::vector<int> candidates(const plan::Query& q) {
    const table::Table& t = *q.tables[0];
    if (!q.access.use_index) {
        return table::live_rows(t);
    }
    const table::Index& ix = t.indexes[q.access.index];
    if (q.access.is_text) {
        return table::rows_of_text(ix, q.access.key_text);
    }
    return table::rows_of_int(ix, q.access.key_int);
}

Ctx new_ctx(const plan::Query& q, const std::vector<int>& rows) {
    return Ctx{q.tables, rows, 0, {}, 0};
}

// Extends every combination of width w by the matching rows of the joined table.
std::vector<int> join(const plan::Query& q, const std::vector<int>& rows, int w, const plan::JoinPlan& j) {
    const table::Table& t = *q.tables[j.slot];
    table::Index built = table::build_index(t, j.col);
    const table::Index* ix = &built;
    if (j.index >= 0) {
        ix = &t.indexes[j.index];
    }
    const table::Column& other = q.tables[j.other_slot]->cols[j.other_col];
    std::vector<int> out;
    int n = static_cast<int>(rows.size()) / w;
    for (int c = 0; c < n; ++c) {
        int base = c * w;
        int row = rows[base + j.other_slot];
        const std::vector<int>& matches =
            j.is_text ? table::rows_of_text(*ix, other.texts[row]) : table::rows_of_int(*ix, other.ints[row]);
        for (int m : matches) {
            for (int i = 0; i < w; ++i) {
                out.push_back(rows[base + i]);
            }
            out.push_back(m);
        }
    }
    return out;
}

// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
std::vector<int> matching_rows(const plan::Query& q) {
    std::vector<int> rows = candidates(q);
    if (!q.has_filter) {
        return rows;
    }
    Ctx x = new_ctx(q, rows);
    std::vector<int> out;
    for (int i = 0; i < static_cast<int>(rows.size()); ++i) {
        x.base = i;
        if (eval_int(*q.filter, x) != 0) {
            out.push_back(rows[i]);
        }
    }
    return out;
}

// ---- SELECT ----

void add_columns(const plan::Query& q, Result& r) {
    r.is_table = true;
    for (const plan::OutCol& o : q.outs) {
        r.names.push_back(o.name);
        r.is_text.push_back(o.is_text);
        r.ints.emplace_back();
        r.texts.emplace_back();
    }
}

void emit_row(const plan::Query& q, Result& r, const Ctx& x) {
    for (std::size_t i = 0; i < q.outs.size(); ++i) {
        const plan::OutCol& o = q.outs[i];
        if (o.is_text) {
            r.texts[i].push_back(eval_text(*o.code, x));
        } else {
            r.ints[i].push_back(eval_int(*o.code, x));
        }
    }
}

// the GROUP BY values of the current combination as one text
std::string group_key(const plan::Query& q, const Ctx& x) {
    std::string key;
    for (std::size_t i = 0; i < q.group.size(); ++i) {
        if (q.group_text[i]) {
            const std::string& s = eval_text(*q.group[i], x);
            key += std::to_string(s.size()) + ":" + s + ";";
        } else {
            key += std::to_string(eval_int(*q.group[i], x)) + ";";
        }
    }
    return key;
}

// Groups the combinations at bases and emits one output row per group; returns the number of groups.
int grouped(const plan::Query& q, Result& r, Ctx& x, const std::vector<int>& bases) {
    int na = static_cast<int>(q.aggs.size());
    std::vector<int> firsts;
    std::unordered_map<std::string, int> ids;
    std::vector<std::int64_t> cnt;
    std::vector<std::int64_t> total;
    std::vector<std::int64_t> low;
    std::vector<std::int64_t> high;
    if (q.group.empty()) {
        firsts.push_back(bases.empty() ? -1 : bases[0]);
        for (int a = 0; a < na; ++a) {
            cnt.push_back(0);
            total.push_back(0);
            low.push_back(0);
            high.push_back(0);
        }
    }
    for (int b : bases) {
        x.base = b;
        int g = 0;
        if (!q.group.empty()) {
            std::string key = group_key(q, x);
            auto it = ids.find(key);
            if (it != ids.end()) {
                g = it->second;
            } else {
                g = static_cast<int>(firsts.size());
                ids.emplace(std::move(key), g);
                firsts.push_back(b);
                for (int a = 0; a < na; ++a) {
                    cnt.push_back(0);
                    total.push_back(0);
                    low.push_back(0);
                    high.push_back(0);
                }
            }
        }
        for (int a = 0; a < na; ++a) {
            int at = g * na + a;
            const plan::AggSpec& spec = q.aggs[a];
            cnt[at] += 1;
            if (spec.func != ast::AGG_COUNT) {
                std::int64_t v = eval_int(*spec.arg, x);
                total[at] += v;
                if (cnt[at] == 1 || v < low[at]) {
                    low[at] = v;
                }
                if (cnt[at] == 1 || v > high[at]) {
                    high[at] = v;
                }
            }
        }
    }
    std::vector<std::int64_t> values;
    for (std::size_t at = 0; at < cnt.size(); ++at) {
        int f = q.aggs[at % na].func;
        std::int64_t v = 0;
        if (f == ast::AGG_COUNT) {
            v = cnt[at];
        } else if (f == ast::AGG_SUM) {
            v = total[at];
        } else if (f == ast::AGG_MIN) {
            v = low[at];
        } else if (f == ast::AGG_MAX) {
            v = high[at];
        } else if (cnt[at] > 0) {
            v = total[at] / cnt[at];
        }
        values.push_back(v);
    }
    x.aggs = std::move(values);
    for (int g = 0; g < static_cast<int>(firsts.size()); ++g) {
        x.base = firsts[g];
        x.agg_base = g * na;
        emit_row(q, r, x);
    }
    return static_cast<int>(firsts.size());
}

// true when output row a comes before row b
bool before(const Result& r, const std::vector<plan::SortKey>& keys, int a, int b) {
    for (const plan::SortKey& k : keys) {
        int c = 0;
        if (r.is_text[k.col]) {
            c = compare_text(r.texts[k.col][a], r.texts[k.col][b]);
        } else {
            c = compare_long(r.ints[k.col][a], r.ints[k.col][b]);
        }
        if (c != 0) {
            if (k.desc) {
                return c > 0;
            }
            return c < 0;
        }
    }
    return false;
}

}  // namespace

Result run_select(const plan::Query& q) {
    Result r;
    add_columns(q, r);
    std::vector<int> rows = candidates(q);
    int w = 1;
    for (const plan::JoinPlan& j : q.joins) {
        rows = join(q, rows, w, j);
        w += 1;
    }
    Ctx x = new_ctx(q, rows);
    std::vector<int> bases;
    int combos = static_cast<int>(rows.size()) / w;
    for (int c = 0; c < combos; ++c) {
        x.base = c * w;
        if (!q.has_filter || eval_int(*q.filter, x) != 0) {
            bases.push_back(c * w);
        }
    }
    int n = 0;
    if (q.grouped) {
        n = grouped(q, r, x, bases);
    } else {
        for (int b : bases) {
            x.base = b;
            emit_row(q, r, x);
        }
        n = static_cast<int>(bases.size());
    }
    std::vector<int> order(n);
    std::iota(order.begin(), order.end(), 0);
    if (!q.keys.empty()) {
        std::stable_sort(order.begin(), order.end(), [&](int a, int b) { return before(r, q.keys, a, b); });
    }
    if (q.has_limit && static_cast<std::int64_t>(n) > q.limit) {
        std::vector<int> kept;
        for (int i = 0; i < static_cast<int>(q.limit); ++i) {
            kept.push_back(order[i]);
        }
        r.order = std::move(kept);
    } else {
        r.order = std::move(order);
    }
    return r;
}

namespace {

// ---- changes ----

Result insert(table::Db& db, const ast::Insert& ins, const std::string& src) {
    int at = table::find_table(db, ins.table);
    if (at < 0) {
        return error("unknown table " + ins.table);
    }
    table::Table& t = *db.tables[at];
    std::size_t n = t.cols.size();
    if (ins.values.size() != n) {
        return error("wrong number of values");
    }
    std::vector<std::int64_t> ints(n, 0);
    std::vector<std::string> texts(n, "");
    for (std::size_t i = 0; i < n; ++i) {
        const ast::Node& v = ins.values[i];
        bool ok = false;
        if (v.e->kind == ast::ExprKind::Num) {
            ok = !t.cols[i].is_text;
            ints[i] = v.e->num;
        } else if (v.e->kind == ast::ExprKind::Str) {
            ok = t.cols[i].is_text;
            texts[i] = v.e->text;
        }
        if (!ok) {
            return error("type mismatch in " + src.substr(v.start, v.end - v.start));
        }
    }
    table::add_row(t, ints, texts);
    return message("(1 rows inserted)");
}

Result update(const plan::Query& q) {
    table::Table& t = *q.tables[0];
    std::vector<int> rows = matching_rows(q);
    std::vector<int> one{0};
    Ctx x = new_ctx(q, one);
    std::size_t ns = q.outs.size();
    std::vector<std::int64_t> ints(ns, 0);
    std::vector<std::string> texts(ns, "");
    for (int row : rows) {
        one[0] = row;
        x.base = 0;
        for (std::size_t i = 0; i < ns; ++i) {
            if (q.outs[i].is_text) {
                texts[i] = eval_text(*q.outs[i].code, x);
            } else {
                ints[i] = eval_int(*q.outs[i].code, x);
            }
        }
        for (std::size_t i = 0; i < ns; ++i) {
            if (q.outs[i].is_text) {
                table::set_text(t, row, q.set_cols[i], texts[i]);
            } else {
                table::set_int(t, row, q.set_cols[i], ints[i]);
            }
        }
    }
    return message("(" + std::to_string(rows.size()) + " rows updated)");
}

Result delete_rows(const plan::Query& q) {
    table::Table& t = *q.tables[0];
    std::vector<int> rows = matching_rows(q);
    for (int row : rows) {
        table::delete_row(t, row);
    }
    return message("(" + std::to_string(rows.size()) + " rows deleted)");
}

Result create_index(table::Db& db, const ast::CreateIndex& c) {
    int at = table::find_table(db, c.table);
    if (at < 0) {
        return error("unknown table " + c.table);
    }
    table::Table& t = *db.tables[at];
    int col = table::col_index(t, c.col);
    if (col < 0) {
        return error("unknown column " + c.col);
    }
    if (!table::create_index(t, col)) {
        return error("duplicate index");
    }
    return message("(index created)");
}

}  // namespace

// Parses, plans and runs one statement.
Result execute(table::Db& db, const std::string& src) {
    parser::Parsed parsed = parser::parse(src);
    if (!parsed.err.empty()) {
        return error(parsed.err);
    }
    const ast::Stmt& stmt = parsed.stmt;
    switch (stmt.kind) {
        case ast::StmtKind::SelectStmt: {
            plan::Query q = plan::plan_select(db, stmt.select, src);
            if (!q.err.empty()) {
                return error(q.err);
            }
            return run_select(q);
        }
        case ast::StmtKind::ExplainStmt: {
            plan::Query q = plan::plan_select(db, stmt.select, src);
            if (!q.err.empty()) {
                return error(q.err);
            }
            Result r;
            r.lines = plan::explain(q);
            return r;
        }
        case ast::StmtKind::InsertStmt:
            return insert(db, stmt.insert, src);
        case ast::StmtKind::UpdateStmt: {
            plan::Query q = plan::plan_update(db, stmt.update, src);
            if (!q.err.empty()) {
                return error(q.err);
            }
            return update(q);
        }
        case ast::StmtKind::DeleteStmt: {
            plan::Query q = plan::plan_delete(db, stmt.del, src);
            if (!q.err.empty()) {
                return error(q.err);
            }
            return delete_rows(q);
        }
        case ast::StmtKind::IndexStmt:
            return create_index(db, stmt.index);
        case ast::StmtKind::NoStmt:
            return error("empty statement");
    }
    return error("empty statement");
}

}  // namespace exec
