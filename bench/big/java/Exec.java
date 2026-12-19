// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

// The result of one statement.
final class Result {
    String err = "";    // "" when the statement worked
    boolean isTable;    // SELECT: names, columns and order are set; else lines
    List<String> lines = new ArrayList<>();
    final List<String> names = new ArrayList<>();
    final List<Boolean> isText = new ArrayList<>();
    final List<List<Long>> ints = new ArrayList<>();     // per output column, used for integer columns
    final List<List<String>> texts = new ArrayList<>();  // per output column, used for text columns
    List<Integer> order = new ArrayList<>();             // the rows of the result, after ORDER BY and LIMIT

    int rowCount() {
        return order.size();
    }
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
final class Ctx {
    static final int NONE = -1;
    final Table[] tables;
    final List<Integer> rows; // combinations, one row number per table, one after the other
    int base = 0;             // where the current combination starts in rows, or NONE
    long[] aggs = new long[0];
    int aggBase;

    Ctx(Table[] tables, List<Integer> rows) {
        this.tables = tables;
        this.rows = rows;
    }
}

final class Exec {
    private Exec() {}

    private static Result error(String msg) {
        Result r = new Result();
        r.err = msg;
        return r;
    }

    private static Result message(String line) {
        Result r = new Result();
        r.lines.add(line);
        return r;
    }

    // ---- expressions ----

    private static long flag(boolean b) {
        return b ? 1 : 0;
    }

    private static long arith(int op, long a, long b) {
        return switch (op) {
            case Ast.OP_ADD -> a + b;
            case Ast.OP_SUB -> a - b;
            case Ast.OP_MUL -> a * b;
            case Ast.OP_DIV -> b == 0 ? 0 : a / b;
            default -> b == 0 ? 0 : a % b;
        };
    }

    private static long testCmp(int op, int c) {
        return switch (op) {
            case Ast.OP_EQ -> flag(c == 0);
            case Ast.OP_NE -> flag(c != 0);
            case Ast.OP_LT -> flag(c < 0);
            case Ast.OP_LE -> flag(c <= 0);
            case Ast.OP_GT -> flag(c > 0);
            default -> flag(c >= 0);
        };
    }

    static long evalInt(Code c, Ctx x) {
        return switch (c) {
            case Code.IntLit v -> v.value();
            case Code.IntCol k -> x.base == Ctx.NONE ? 0 : x.tables[k.slot()].cols.get(k.col()).ints.get(x.rows.get(x.base + k.slot()));
            case Code.AggVal a -> x.aggs[x.aggBase + a.index()];
            case Code.Neg n -> -evalInt(n.a(), x);
            case Code.Not n -> flag(evalInt(n.a(), x) == 0);
            case Code.And n -> flag(evalInt(n.a(), x) != 0 && evalInt(n.b(), x) != 0);
            case Code.Or n -> flag(evalInt(n.a(), x) != 0 || evalInt(n.b(), x) != 0);
            case Code.Arith n -> arith(n.op(), evalInt(n.a(), x), evalInt(n.b(), x));
            case Code.CmpInt n -> testCmp(n.op(), Long.compare(evalInt(n.a(), x), evalInt(n.b(), x)));
            case Code.CmpText n -> testCmp(n.op(), evalText(n.a(), x).compareTo(evalText(n.b(), x)));
            case Code.Contains n -> flag(evalText(n.a(), x).contains(evalText(n.b(), x)));
            case Code.Starts n -> flag(evalText(n.a(), x).startsWith(evalText(n.b(), x)));
            default -> 0;
        };
    }

    static String evalText(Code c, Ctx x) {
        return switch (c) {
            case Code.TextLit s -> s.text();
            case Code.TextCol k -> x.base == Ctx.NONE ? "" : x.tables[k.slot()].cols.get(k.col()).texts.get(x.rows.get(x.base + k.slot()));
            default -> "";
        };
    }

    // ---- rows ----

    // rows of the first table: the rows of the chosen index key, or all live rows
    private static List<Integer> candidates(Db db, Query q) {
        Table t = db.tables.get(q.tables.get(0));
        if (!q.access.useIndex()) {
            return Tables.liveRows(t);
        }
        Index ix = t.indexes.get(q.access.index());
        if (q.access.isText()) {
            return new ArrayList<>(Tables.rowsOfText(ix, q.access.keyText()));
        }
        return new ArrayList<>(Tables.rowsOfInt(ix, q.access.keyInt()));
    }

    private static Ctx newCtx(Db db, Query q, List<Integer> rows) {
        Table[] tables = new Table[q.tables.size()];
        for (int i = 0; i < tables.length; i++) {
            tables[i] = db.tables.get(q.tables.get(i));
        }
        return new Ctx(tables, rows);
    }

    // Extends every combination of width w by the matching rows of the joined table.
    private static List<Integer> join(Db db, Query q, List<Integer> rows, int w, JoinPlan j) {
        Table t = db.tables.get(q.tables.get(j.slot()));
        // built even when the table has an index, as the Fledge version does
        Index built = Tables.buildIndex(t, j.col());
        Index ix = j.index() >= 0 ? t.indexes.get(j.index()) : built;
        Column other = db.tables.get(q.tables.get(j.otherSlot())).cols.get(j.otherCol());
        List<Integer> out = new ArrayList<>();
        int n = rows.size() / w;
        for (int c = 0; c < n; c++) {
            int base = c * w;
            int row = rows.get(base + j.otherSlot());
            List<Integer> matches = j.isText() ? Tables.rowsOfText(ix, other.texts.get(row)) : Tables.rowsOfInt(ix, other.ints.get(row));
            for (int m : matches) {
                out.addAll(rows.subList(base, base + w));
                out.add(m);
            }
        }
        return out;
    }

    // Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
    private static List<Integer> matchingRows(Db db, Query q) {
        List<Integer> rows = candidates(db, q);
        if (!q.hasFilter) {
            return rows;
        }
        Ctx x = newCtx(db, q, rows);
        List<Integer> out = new ArrayList<>();
        for (int i = 0; i < rows.size(); i++) {
            x.base = i;
            if (evalInt(q.filter, x) != 0) {
                out.add(rows.get(i));
            }
        }
        return out;
    }

    // ---- SELECT ----

    private static void addColumns(Query q, Result r) {
        r.isTable = true;
        for (OutCol o : q.outs) {
            r.names.add(o.name());
            r.isText.add(o.isText());
            r.ints.add(new ArrayList<>());
            r.texts.add(new ArrayList<>());
        }
    }

    private static void emitRow(Query q, Result r, Ctx x) {
        for (int i = 0; i < q.outs.size(); i++) {
            OutCol o = q.outs.get(i);
            if (o.isText()) {
                r.texts.get(i).add(evalText(o.code(), x));
            } else {
                r.ints.get(i).add(evalInt(o.code(), x));
            }
        }
    }

    // the GROUP BY values of the current combination as one text
    private static String groupKey(Query q, Ctx x) {
        StringBuilder key = new StringBuilder();
        for (int i = 0; i < q.group.size(); i++) {
            if (q.groupText.get(i)) {
                String s = evalText(q.group.get(i), x);
                key.append(s.length()).append(':').append(s).append(';');
            } else {
                key.append(evalInt(q.group.get(i), x)).append(';');
            }
        }
        return key.toString();
    }

    // Groups the combinations at bases and emits one output row per group; returns the number of groups.
    private static int grouped(Query q, Result r, Ctx x, List<Integer> bases) {
        int na = q.aggs.size();
        List<Integer> firsts = new ArrayList<>(); // Ctx.NONE when there is no row
        Map<String, Integer> ids = new HashMap<>();
        List<Long> cnt = new ArrayList<>();
        List<Long> total = new ArrayList<>();
        List<Long> low = new ArrayList<>();
        List<Long> high = new ArrayList<>();
        Runnable grow = () -> {
            for (List<Long> v : List.of(cnt, total, low, high)) {
                for (int i = 0; i < na; i++) {
                    v.add(0L);
                }
            }
        };
        if (q.group.isEmpty()) {
            firsts.add(bases.isEmpty() ? Ctx.NONE : bases.get(0));
            grow.run();
        }
        for (int b : bases) {
            x.base = b;
            int g = 0;
            if (!q.group.isEmpty()) {
                String key = groupKey(q, x);
                Integer at = ids.get(key);
                if (at != null) {
                    g = at;
                } else {
                    g = firsts.size();
                    ids.put(key, g);
                    firsts.add(b);
                    grow.run();
                }
            }
            for (int a = 0; a < na; a++) {
                AggSpec spec = q.aggs.get(a);
                int at = g * na + a;
                cnt.set(at, cnt.get(at) + 1);
                if (spec.func() != Ast.AGG_COUNT) {
                    long v = evalInt(spec.arg(), x);
                    total.set(at, total.get(at) + v);
                    if (cnt.get(at) == 1 || v < low.get(at)) {
                        low.set(at, v);
                    }
                    if (cnt.get(at) == 1 || v > high.get(at)) {
                        high.set(at, v);
                    }
                }
            }
        }
        long[] values = new long[cnt.size()];
        for (int at = 0; at < cnt.size(); at++) {
            values[at] = switch (q.aggs.get(at % na).func()) {
                case Ast.AGG_COUNT -> cnt.get(at);
                case Ast.AGG_SUM -> total.get(at);
                case Ast.AGG_MIN -> low.get(at);
                case Ast.AGG_MAX -> high.get(at);
                default -> cnt.get(at) > 0 ? total.get(at) / cnt.get(at) : 0;
            };
        }
        x.aggs = values;
        for (int g = 0; g < firsts.size(); g++) {
            x.base = firsts.get(g);
            x.aggBase = g * na;
            emitRow(q, r, x);
        }
        return firsts.size();
    }

    // the order of output rows a and b by the sort keys (negative when a comes first)
    private static int compareRows(Result r, List<SortKey> keys, int a, int b) {
        for (SortKey k : keys) {
            int c = r.isText.get(k.col())
                ? r.texts.get(k.col()).get(a).compareTo(r.texts.get(k.col()).get(b))
                : Long.compare(r.ints.get(k.col()).get(a), r.ints.get(k.col()).get(b));
            if (c != 0) {
                return k.desc() ? -c : c;
            }
        }
        return 0;
    }

    static Result runSelect(Db db, Query q) {
        Result r = new Result();
        addColumns(q, r);
        List<Integer> rows = candidates(db, q);
        int w = 1;
        for (JoinPlan j : q.joins) {
            rows = join(db, q, rows, w, j);
            w++;
        }
        Ctx x = newCtx(db, q, rows);
        List<Integer> bases = new ArrayList<>();
        for (int c = 0; c < rows.size() / w; c++) {
            x.base = c * w;
            if (!q.hasFilter || evalInt(q.filter, x) != 0) {
                bases.add(c * w);
            }
        }
        int n;
        if (q.grouped) {
            n = grouped(q, r, x, bases);
        } else {
            for (int b : bases) {
                x.base = b;
                emitRow(q, r, x);
            }
            n = bases.size();
        }
        List<Integer> order = new ArrayList<>(n);
        for (int i = 0; i < n; i++) {
            order.add(i);
        }
        if (!q.keys.isEmpty()) {
            order.sort((a, b) -> compareRows(r, q.keys, a, b)); // stable
        }
        if (q.hasLimit && n > q.limit) {
            order = new ArrayList<>(order.subList(0, (int) Math.max(q.limit, 0)));
        }
        r.order = order;
        return r;
    }

    // ---- changes ----

    private static Result insert(Db db, Insert ins, String src) {
        int at = Tables.findTable(db, ins.table());
        if (at < 0) {
            return error("unknown table " + ins.table());
        }
        Table t = db.tables.get(at);
        int n = t.cols.size();
        if (ins.values().size() != n) {
            return error("wrong number of values");
        }
        long[] ints = new long[n];
        String[] texts = new String[n];
        Arrays.fill(texts, "");
        for (int i = 0; i < n; i++) {
            Node v = ins.values().get(i);
            boolean ok = switch (v.e()) {
                case Expr.Num k -> {
                    ints[i] = k.value();
                    yield !t.cols.get(i).isText;
                }
                case Expr.Str s -> {
                    texts[i] = s.text();
                    yield t.cols.get(i).isText;
                }
                default -> false;
            };
            if (!ok) {
                return error("type mismatch in " + src.substring(v.start(), v.end()));
            }
        }
        Tables.addRow(t, ints, texts);
        return message("(1 rows inserted)");
    }

    private static Result update(Db db, Query q) {
        List<Integer> rows = matchingRows(db, q);
        int ns = q.outs.size();
        long[] ints = new long[ns];
        String[] texts = new String[ns];
        for (int row : rows) {
            // all new values from the old row first
            Ctx x = newCtx(db, q, List.of(row));
            for (int i = 0; i < ns; i++) {
                OutCol o = q.outs.get(i);
                if (o.isText()) {
                    texts[i] = evalText(o.code(), x);
                } else {
                    ints[i] = evalInt(o.code(), x);
                }
            }
            Table t = db.tables.get(q.tables.get(0));
            for (int i = 0; i < ns; i++) {
                if (q.outs.get(i).isText()) {
                    Tables.setText(t, row, q.setCols.get(i), texts[i]);
                } else {
                    Tables.setInt(t, row, q.setCols.get(i), ints[i]);
                }
            }
        }
        return message("(" + rows.size() + " rows updated)");
    }

    private static Result delete(Db db, Query q) {
        List<Integer> rows = matchingRows(db, q);
        Table t = db.tables.get(q.tables.get(0));
        for (int row : rows) {
            Tables.deleteRow(t, row);
        }
        return message("(" + rows.size() + " rows deleted)");
    }

    private static Result createIndex(Db db, CreateIndex c) {
        int at = Tables.findTable(db, c.table());
        if (at < 0) {
            return error("unknown table " + c.table());
        }
        Table t = db.tables.get(at);
        int col = Tables.colIndex(t, c.col());
        if (col < 0) {
            return error("unknown column " + c.col());
        }
        if (!Tables.createIndex(t, col)) {
            return error("duplicate index");
        }
        return message("(index created)");
    }

    // Parses, plans and runs one statement.
    static Result execute(Db db, String src) {
        Parsed parsed = Parser.parse(src);
        if (!parsed.err().isEmpty()) {
            return error(parsed.err());
        }
        switch (parsed.stmt()) {
            case Stmt.SelectStmt s -> {
                Query q = Plan.planSelect(db, s.s(), src);
                return q.err.isEmpty() ? runSelect(db, q) : error(q.err);
            }
            case Stmt.ExplainStmt s -> {
                Query q = Plan.planSelect(db, s.s(), src);
                if (!q.err.isEmpty()) {
                    return error(q.err);
                }
                Result r = new Result();
                r.lines = Plan.explain(db, q);
                return r;
            }
            case Stmt.InsertStmt i -> {
                return insert(db, i.i(), src);
            }
            case Stmt.UpdateStmt u -> {
                Query q = Plan.planUpdate(db, u.u(), src);
                return q.err.isEmpty() ? update(db, q) : error(q.err);
            }
            case Stmt.DeleteStmt d -> {
                Query q = Plan.planDelete(db, d.d(), src);
                return q.err.isEmpty() ? delete(db, q) : error(q.err);
            }
            case Stmt.IndexStmt c -> {
                return createIndex(db, c.c());
            }
            case Stmt.NoStmt e -> {
                return error("empty statement");
            }
        }
    }
}
