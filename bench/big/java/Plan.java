// Binds names of a statement to tables and columns, checks types and picks the access path.
import java.util.ArrayList;
import java.util.List;

// An expression with columns resolved and types checked.
sealed interface Code {
    record IntLit(long value) implements Code {}
    record TextLit(String text) implements Code {}
    record IntCol(int slot, int col) implements Code {} // slot of the table in the query, column
    record TextCol(int slot, int col) implements Code {}
    record AggVal(int index) implements Code {} // value of the aggregate with this number in the current group
    record Neg(Code a) implements Code {}
    record Not(Code a) implements Code {}
    record And(Code a, Code b) implements Code {}
    record Or(Code a, Code b) implements Code {}
    record Arith(int op, Code a, Code b) implements Code {}   // Ast.OP_ADD .. Ast.OP_MOD
    record CmpInt(int op, Code a, Code b) implements Code {}  // Ast.OP_EQ .. Ast.OP_GE
    record CmpText(int op, Code a, Code b) implements Code {}
    record Contains(Code a, Code b) implements Code {}
    record Starts(Code a, Code b) implements Code {}
}

record Bound(Code code, boolean isText) {}

record AggSpec(int func, Code arg) {} // arg is not used by COUNT

// where the rows of the first table come from
record Access(boolean useIndex, int index, int col, boolean isText, long keyInt, String keyText) {}

record JoinPlan(
    int slot,      // slot of the joined table
    int col,       // its ON column
    int otherSlot, // the earlier table of the ON condition
    int otherCol,
    boolean isText,
    int index) {}  // index of the joined table on col, or -1 for a temporary hash table

record OutCol(String name, Code code, boolean isText) {}

record SortKey(int col, boolean desc) {} // col: output column

final class Query {
    String err = "";
    final List<Integer> tables = new ArrayList<>(); // positions in the database: FROM table, then the joined ones (the slots)
    final List<String> names = new ArrayList<>();
    Access access = new Access(false, 0, 0, false, 0, "");
    final List<JoinPlan> joins = new ArrayList<>();
    boolean hasFilter;
    Code filter = new Code.IntLit(1);
    final List<Code> group = new ArrayList<>();
    final List<Boolean> groupText = new ArrayList<>();
    boolean grouped; // GROUP BY or aggregates: output rows are groups
    List<AggSpec> aggs = new ArrayList<>();
    final List<OutCol> outs = new ArrayList<>();      // output columns; for UPDATE the new values
    final List<Integer> setCols = new ArrayList<>();  // UPDATE: the column each of outs goes to
    final List<SortKey> keys = new ArrayList<>();
    boolean hasLimit;
    long limit;
}

record ColPos(int slot, int col, boolean isText) {
    Code code() {
        return isText ? new Code.TextCol(slot, col) : new Code.IntCol(slot, col);
    }
}

final class Binder {
    private final String src;
    private final Db db;
    private final List<Integer> tables;
    private final List<String> names;
    int visible; // only the first slots can be named (ON conditions)
    boolean aggsOk;
    private boolean inAgg;
    List<AggSpec> aggs = new ArrayList<>();
    String err = "";

    Binder(String src, Db db, Query q) {
        this.src = src;
        this.db = db;
        this.tables = new ArrayList<>(q.tables);
        this.names = new ArrayList<>(q.names);
        this.visible = q.tables.size();
    }

    private static Bound bad() {
        return new Bound(new Code.IntLit(0), false);
    }

    Table table(int slot) {
        return db.tables.get(tables.get(slot));
    }

    void fail(String msg) {
        if (err.isEmpty()) {
            err = msg;
        }
    }

    String textOf(Node n) {
        return src.substring(n.start(), n.end());
    }

    void mismatch(Node n) {
        fail("type mismatch in " + textOf(n));
    }

    private static String colName(String qual, String col) {
        return qual.isEmpty() ? col : qual + "." + col;
    }

    // Finds a column: table.col, or col alone if exactly one visible table has it; null if there is none.
    ColPos resolve(String qual, String col) {
        if (!qual.isEmpty()) {
            for (int s = 0; s < visible; s++) {
                if (names.get(s).equals(qual)) {
                    Table t = table(s);
                    int ci = Tables.colIndex(t, col);
                    if (ci < 0) {
                        break;
                    }
                    return new ColPos(s, ci, t.cols.get(ci).isText);
                }
            }
            fail("unknown column " + colName(qual, col));
            return null;
        }
        int foundSlot = -1, foundCol = -1, count = 0;
        for (int s = 0; s < visible; s++) {
            int ci = Tables.colIndex(table(s), col);
            if (ci >= 0) {
                count++;
                if (foundSlot < 0) {
                    foundSlot = s;
                    foundCol = ci;
                }
            }
        }
        if (count == 0) {
            fail("unknown column " + col);
            return null;
        }
        if (count > 1) {
            fail("ambiguous column " + col);
            return null;
        }
        return new ColPos(foundSlot, foundCol, table(foundSlot).cols.get(foundCol).isText);
    }

    private Bound aggregate(Node n, int func, Node arg) {
        if (!aggsOk || inAgg) {
            fail("aggregate not allowed here");
            return bad();
        }
        Code code = new Code.IntLit(0);
        if (arg != null) {
            inAgg = true;
            Bound x = bind(arg);
            inAgg = false;
            if (!err.isEmpty()) {
                return bad();
            }
            if (x.isText() && func != Ast.AGG_COUNT) {
                mismatch(n);
                return bad();
            }
            code = x.code();
        }
        aggs.add(new AggSpec(func, code));
        return new Bound(new Code.AggVal(aggs.size() - 1), false);
    }

    private Bound binary(Node n, int op, Bound l, Bound r) {
        Code lc = l.code(), rc = r.code();
        if (op == Ast.OP_CONTAINS || op == Ast.OP_STARTS) {
            if (!l.isText() || !r.isText()) {
                mismatch(n);
                return bad();
            }
            if (op == Ast.OP_CONTAINS) {
                return new Bound(new Code.Contains(lc, rc), false);
            }
            return new Bound(new Code.Starts(lc, rc), false);
        }
        if (op >= Ast.OP_EQ && op <= Ast.OP_GE) {
            if (l.isText() != r.isText()) {
                mismatch(n);
                return bad();
            }
            if (l.isText()) {
                return new Bound(new Code.CmpText(op, lc, rc), false);
            }
            return new Bound(new Code.CmpInt(op, lc, rc), false);
        }
        // arithmetic, AND, OR: integers only
        if (l.isText() || r.isText()) {
            mismatch(n);
            return bad();
        }
        if (op == Ast.OP_AND) {
            return new Bound(new Code.And(lc, rc), false);
        }
        if (op == Ast.OP_OR) {
            return new Bound(new Code.Or(lc, rc), false);
        }
        return new Bound(new Code.Arith(op, lc, rc), false);
    }

    // Binds an expression; on an error err is set and the result is a placeholder.
    Bound bind(Node n) {
        if (!err.isEmpty()) {
            return bad();
        }
        return switch (n.e()) {
            case Expr.Num v -> new Bound(new Code.IntLit(v.value()), false);
            case Expr.Str s -> new Bound(new Code.TextLit(s.text()), true);
            case Expr.Col c -> {
                ColPos p = resolve(c.table(), c.name());
                yield p == null ? bad() : new Bound(p.code(), p.isText());
            }
            case Expr.Unary u -> {
                Bound x = bind(u.a());
                if (!err.isEmpty()) {
                    yield bad();
                }
                if (x.isText()) {
                    mismatch(n);
                    yield bad();
                }
                if (u.op() == Ast.OP_NEG) {
                    yield new Bound(new Code.Neg(x.code()), false);
                }
                yield new Bound(new Code.Not(x.code()), false);
            }
            case Expr.Binary b -> {
                Bound l = bind(b.a());
                Bound r = bind(b.b());
                if (!err.isEmpty()) {
                    yield bad();
                }
                yield binary(n, b.op(), l, r);
            }
            case Expr.Agg a -> aggregate(n, a.func(), a.arg());
            case Expr.CountStar c -> aggregate(n, Ast.AGG_COUNT, null);
        };
    }

    // Binds a WHERE condition, which must be an integer.
    Code bindCond(Node n) {
        aggsOk = false;
        Bound x = bind(n);
        if (err.isEmpty() && x.isText()) {
            mismatch(n);
        }
        return x.code();
    }
}

final class Plan {
    private Plan() {}

    private static boolean addTable(Query q, Db db, String name) {
        int at = Tables.findTable(db, name);
        if (at < 0) {
            q.err = "unknown table " + name;
            return false;
        }
        q.tables.add(at);
        q.names.add(name);
        return true;
    }

    // ---- access path ----

    // the conjuncts of a chain of AND, in source order
    private static void conjuncts(Node n, List<Node> out) {
        if (n.e() instanceof Expr.Binary b && b.op() == Ast.OP_AND) {
            conjuncts(b.a(), out);
            conjuncts(b.b(), out);
            return;
        }
        out.add(n);
    }

    // Uses an index for "col = literal" when col is an indexed column of the first table.
    private static boolean tryIndex(Binder b, Query q, Node col, Node lit) {
        if (!(col.e() instanceof Expr.Col c)) {
            return false;
        }
        long keyInt = 0;
        String keyText = "";
        switch (lit.e()) {
            case Expr.Num v -> keyInt = v.value();
            case Expr.Str s -> keyText = s.text();
            default -> {
                return false;
            }
        }
        ColPos p = b.resolve(c.table(), c.name());
        if (p == null || p.slot() != 0) {
            return false;
        }
        int at = Tables.findIndex(b.table(0), p.col());
        if (at < 0) {
            return false;
        }
        q.access = new Access(true, at, p.col(), p.isText(), keyInt, keyText);
        return true;
    }

    private static void chooseAccess(Binder b, Query q, boolean hasWhere, Node cond) {
        if (!hasWhere) {
            return;
        }
        List<Node> parts = new ArrayList<>();
        conjuncts(cond, parts);
        for (Node n : parts) {
            if (n.e() instanceof Expr.Binary e && e.op() == Ast.OP_EQ && (tryIndex(b, q, e.a(), e.b()) || tryIndex(b, q, e.b(), e.a()))) {
                return;
            }
        }
    }

    // ---- statements ----

    private static void planJoin(Binder b, Query q, int k, Join j) {
        int slot = k + 1;
        b.visible = slot + 1;
        b.aggsOk = false;
        String lq = "", lc = "", rq = "", rc = "", rightText = "";
        if (j.cond().e() instanceof Expr.Binary cond) {
            if (cond.a().e() instanceof Expr.Col l) {
                lq = l.table();
                lc = l.name();
            }
            if (cond.b().e() instanceof Expr.Col r) {
                rq = r.table();
                rc = r.name();
            }
            rightText = b.textOf(cond.b());
        }
        ColPos lp = b.resolve(lq, lc);
        if (lp == null) {
            return;
        }
        ColPos rp = b.resolve(rq, rc);
        if (rp == null) {
            return;
        }
        ColPos mine = lp;
        ColPos other = rp;
        if (rp.slot() == slot && lp.slot() < slot) {
            mine = rp;
            other = lp;
        } else if (!(lp.slot() == slot && rp.slot() < slot)) {
            b.fail("unknown column " + rightText);
            return;
        }
        if (mine.isText() != other.isText()) {
            b.mismatch(j.cond());
            return;
        }
        int index = Tables.findIndex(b.table(slot), mine.col());
        q.joins.add(new JoinPlan(slot, mine.col(), other.slot(), other.col(), mine.isText(), index));
    }

    private static void planOrder(Query q, Select s) {
        for (OrderItem o : s.order) {
            int col = -1;
            if (o.name.isEmpty()) {
                if (o.position >= 1 && o.position <= q.outs.size()) {
                    col = (int) o.position - 1;
                }
            } else {
                for (int i = 0; i < q.outs.size(); i++) {
                    if (q.outs.get(i).name().equals(o.name)) {
                        col = i;
                        break;
                    }
                }
            }
            if (col < 0) {
                q.err = o.name.isEmpty() ? "unknown column " + o.position : "unknown column " + o.name;
                return;
            }
            q.keys.add(new SortKey(col, o.desc));
        }
    }

    // Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
    static Query planSelect(Db db, Select s, String src) {
        Query q = new Query();
        if (!addTable(q, db, s.table)) {
            return q;
        }
        for (Join j : s.joins) {
            if (!addTable(q, db, j.table())) {
                return q;
            }
        }
        Binder b = new Binder(src, db, q);
        if (s.star) {
            for (int slot = 0; slot < q.tables.size(); slot++) {
                Table t = db.tables.get(q.tables.get(slot));
                for (int ci = 0; ci < t.cols.size(); ci++) {
                    Column c = t.cols.get(ci);
                    ColPos p = new ColPos(slot, ci, c.isText);
                    q.outs.add(new OutCol(t.name + "." + c.name, p.code(), p.isText()));
                }
            }
        } else {
            for (Item it : s.items) {
                b.aggsOk = true;
                Bound x = b.bind(it.expr());
                String name = it.alias().isEmpty() ? it.text() : it.alias();
                q.outs.add(new OutCol(name, x.code(), x.isText()));
            }
        }
        for (int k = 0; k < s.joins.size(); k++) {
            if (b.err.isEmpty()) {
                planJoin(b, q, k, s.joins.get(k));
            }
        }
        b.visible = q.tables.size();
        if (s.hasWhere) {
            q.hasFilter = true;
            q.filter = b.bindCond(s.cond);
        }
        for (Node g : s.group) {
            b.aggsOk = false;
            Bound x = b.bind(g);
            q.group.add(x.code());
            q.groupText.add(x.isText());
        }
        if (!b.err.isEmpty()) {
            q.err = b.err;
            return q;
        }
        q.aggs = b.aggs;
        b.aggs = new ArrayList<>();
        q.grouped = !q.group.isEmpty() || !q.aggs.isEmpty();
        planOrder(q, s);
        if (!q.err.isEmpty()) {
            return q;
        }
        q.hasLimit = s.hasLimit;
        q.limit = s.limit;
        chooseAccess(b, q, s.hasWhere, s.cond);
        return q;
    }

    // Plans UPDATE: outs[i] is the new value of column setCols[i].
    static Query planUpdate(Db db, Update u, String src) {
        Query q = new Query();
        if (!addTable(q, db, u.table)) {
            return q;
        }
        Binder b = new Binder(src, db, q);
        Table t = db.tables.get(q.tables.get(0));
        for (Assign a : u.sets) {
            int ci = Tables.colIndex(t, a.col());
            if (ci < 0) {
                b.fail("unknown column " + a.col());
                break;
            }
            b.aggsOk = false;
            Bound x = b.bind(a.expr());
            if (b.err.isEmpty() && x.isText() != t.cols.get(ci).isText) {
                b.mismatch(a.expr());
            }
            q.outs.add(new OutCol(a.col(), x.code(), x.isText()));
            q.setCols.add(ci);
        }
        if (u.hasWhere) {
            q.hasFilter = true;
            q.filter = b.bindCond(u.cond);
        }
        if (!b.err.isEmpty()) {
            q.err = b.err;
            return q;
        }
        chooseAccess(b, q, u.hasWhere, u.cond);
        return q;
    }

    static Query planDelete(Db db, Delete d, String src) {
        Query q = new Query();
        if (!addTable(q, db, d.table)) {
            return q;
        }
        Binder b = new Binder(src, db, q);
        if (d.hasWhere) {
            q.hasFilter = true;
            q.filter = b.bindCond(d.cond);
        }
        if (!b.err.isEmpty()) {
            q.err = b.err;
            return q;
        }
        chooseAccess(b, q, d.hasWhere, d.cond);
        return q;
    }

    // The lines EXPLAIN prints.
    static List<String> explain(Db db, Query q) {
        List<String> lines = new ArrayList<>();
        Table t = db.tables.get(q.tables.get(0));
        if (q.access.useIndex()) {
            String value = q.access.isText() ? "'" + q.access.keyText() + "'" : Long.toString(q.access.keyInt());
            lines.add("index " + t.name + "." + t.cols.get(q.access.col()).name + " = " + value);
        } else {
            lines.add("scan " + t.name);
        }
        for (JoinPlan j : q.joins) {
            Table jt = db.tables.get(q.tables.get(j.slot()));
            String how = j.index() >= 0 ? "index" : "hash";
            lines.add("join " + jt.name + " by " + how + " " + jt.name + "." + jt.cols.get(j.col()).name);
        }
        if (q.hasFilter) {
            lines.add("filter");
        }
        if (!q.group.isEmpty()) {
            lines.add("group by " + q.group.size() + " columns");
        } else if (!q.aggs.isEmpty()) {
            lines.add("aggregate");
        }
        if (!q.keys.isEmpty()) {
            lines.add("sort by " + q.keys.size() + " keys");
        }
        if (q.hasLimit) {
            lines.add("limit " + q.limit);
        }
        return lines;
    }
}
