// Binds names of a statement to tables and columns, checks types and picks the access path.
namespace Minidb;

// An expression with columns resolved and types checked.
public abstract record Code;
public sealed record IntLit(long Value) : Code;
public sealed record TextLit(string Text) : Code;
public sealed record IntCol(int Slot, int Col) : Code; // slot of the table in the query, column
public sealed record TextCol(int Slot, int Col) : Code;
public sealed record AggVal(int Index) : Code; // value of the aggregate with this number in the current group
public sealed record Neg(Code A) : Code;
public sealed record NotCode(Code A) : Code;
public sealed record AndCode(Code A, Code B) : Code;
public sealed record OrCode(Code A, Code B) : Code;
public sealed record Arith(int Op, Code A, Code B) : Code;   // Op.Add .. Op.Mod
public sealed record CmpInt(int Op, Code A, Code B) : Code;  // Op.Eq .. Op.Ge
public sealed record CmpText(int Op, Code A, Code B) : Code;
public sealed record ContainsCode(Code A, Code B) : Code;
public sealed record StartsCode(Code A, Code B) : Code;

public readonly record struct Bound(Code Code, bool IsText);

public sealed record AggSpec(int Func, Code Arg); // Arg is not used by COUNT

// where the rows of the first table come from
public sealed record Access(bool UseIndex, int Index, int Col, bool IsText, long KeyInt, string KeyText);

public sealed record JoinPlan(
    int Slot,      // slot of the joined table
    int Col,       // its ON column
    int OtherSlot, // the earlier table of the ON condition
    int OtherCol,
    bool IsText,
    int Index);    // index of the joined table on Col, or -1 for a temporary hash table

public sealed record OutCol(string Name, Code Code, bool IsText);

public sealed record SortKey(int Col, bool Desc); // Col: output column

public sealed class Query
{
    public string Err = "";
    public List<int> Tables = new(); // positions in the database: FROM table, then the joined ones (the slots)
    public List<string> Names = new();
    public Access Access = new(false, 0, 0, false, 0, "");
    public List<JoinPlan> Joins = new();
    public bool HasFilter;
    public Code Filter = new IntLit(1);
    public List<Code> Group = new();
    public List<bool> GroupText = new();
    public bool Grouped; // GROUP BY or aggregates: output rows are groups
    public List<AggSpec> Aggs = new();
    public List<OutCol> Outs = new();    // output columns; for UPDATE the new values
    public List<int> SetCols = new();    // UPDATE: the column each of Outs goes to
    public List<SortKey> Keys = new();
    public bool HasLimit;
    public long Limit;
}

readonly record struct ColPos(int Slot, int Col, bool IsText)
{
    public Code Code() => IsText ? new TextCol(Slot, Col) : new IntCol(Slot, Col);
}

sealed class Binder(string src, Db db, Query q)
{
    readonly List<int> tables = new(q.Tables);
    readonly List<string> names = new(q.Names);
    public int Visible = q.Tables.Count; // only the first slots can be named (ON conditions)
    public bool AggsOk;
    bool inAgg;
    public List<AggSpec> Aggs = new();
    public string Err = "";

    static Bound Bad() => new(new IntLit(0), false);

    public Table Table(int slot) => db.Tables[tables[slot]];

    public void Fail(string msg)
    {
        if (Err.Length == 0)
        {
            Err = msg;
        }
    }

    public string TextOf(Node n) => src[n.Start..n.End];

    public void Mismatch(Node n) => Fail($"type mismatch in {TextOf(n)}");

    static string ColName(string qual, string col) => qual.Length == 0 ? col : $"{qual}.{col}";

    // Finds a column: table.col, or col alone if exactly one visible table has it.
    public ColPos? Resolve(string qual, string col)
    {
        if (qual.Length > 0)
        {
            for (int s = 0; s < Visible; s++)
            {
                if (names[s] == qual)
                {
                    var t = Table(s);
                    int ci = Tables.ColIndex(t, col);
                    if (ci < 0)
                    {
                        break;
                    }
                    return new ColPos(s, ci, t.Cols[ci].IsText);
                }
            }
            Fail($"unknown column {ColName(qual, col)}");
            return null;
        }
        int foundSlot = -1, foundCol = -1, count = 0;
        for (int s = 0; s < Visible; s++)
        {
            int ci = Tables.ColIndex(Table(s), col);
            if (ci >= 0)
            {
                count++;
                if (foundSlot < 0)
                {
                    foundSlot = s;
                    foundCol = ci;
                }
            }
        }
        if (count == 0)
        {
            Fail($"unknown column {col}");
            return null;
        }
        if (count > 1)
        {
            Fail($"ambiguous column {col}");
            return null;
        }
        return new ColPos(foundSlot, foundCol, Table(foundSlot).Cols[foundCol].IsText);
    }

    Bound Aggregate(Node n, int func, Node? arg)
    {
        if (!AggsOk || inAgg)
        {
            Fail("aggregate not allowed here");
            return Bad();
        }
        Code code = new IntLit(0);
        if (arg != null)
        {
            inAgg = true;
            var x = Bind(arg);
            inAgg = false;
            if (Err.Length > 0)
            {
                return Bad();
            }
            if (x.IsText && func != AggFunc.Count)
            {
                Mismatch(n);
                return Bad();
            }
            code = x.Code;
        }
        Aggs.Add(new AggSpec(func, code));
        return new Bound(new AggVal(Aggs.Count - 1), false);
    }

    Bound BinaryOp(Node n, int op, Bound l, Bound r)
    {
        if (op == Op.Contains || op == Op.Starts)
        {
            if (!l.IsText || !r.IsText)
            {
                Mismatch(n);
                return Bad();
            }
            if (op == Op.Contains)
            {
                return new Bound(new ContainsCode(l.Code, r.Code), false);
            }
            return new Bound(new StartsCode(l.Code, r.Code), false);
        }
        if (op >= Op.Eq && op <= Op.Ge)
        {
            if (l.IsText != r.IsText)
            {
                Mismatch(n);
                return Bad();
            }
            if (l.IsText)
            {
                return new Bound(new CmpText(op, l.Code, r.Code), false);
            }
            return new Bound(new CmpInt(op, l.Code, r.Code), false);
        }
        // arithmetic, AND, OR: integers only
        if (l.IsText || r.IsText)
        {
            Mismatch(n);
            return Bad();
        }
        if (op == Op.And)
        {
            return new Bound(new AndCode(l.Code, r.Code), false);
        }
        if (op == Op.Or)
        {
            return new Bound(new OrCode(l.Code, r.Code), false);
        }
        return new Bound(new Arith(op, l.Code, r.Code), false);
    }

    // Binds an expression; on an error Err is set and the result is a placeholder.
    public Bound Bind(Node n)
    {
        if (Err.Length > 0)
        {
            return Bad();
        }
        switch (n.E)
        {
            case Num v:
                return new Bound(new IntLit(v.Value), false);
            case Str s:
                return new Bound(new TextLit(s.Text), true);
            case Col c:
                return Resolve(c.Table, c.Name) is ColPos p ? new Bound(p.Code(), p.IsText) : Bad();
            case Unary u:
                {
                    var x = Bind(u.A);
                    if (Err.Length > 0)
                    {
                        return Bad();
                    }
                    if (x.IsText)
                    {
                        Mismatch(n);
                        return Bad();
                    }
                    if (u.Op == Op.Neg)
                    {
                        return new Bound(new Neg(x.Code), false);
                    }
                    return new Bound(new NotCode(x.Code), false);
                }
            case Binary b:
                {
                    var l = Bind(b.A);
                    var r = Bind(b.B);
                    if (Err.Length > 0)
                    {
                        return Bad();
                    }
                    return BinaryOp(n, b.Op, l, r);
                }
            case Agg a:
                return Aggregate(n, a.Func, a.Arg);
            default: // CountStar
                return Aggregate(n, AggFunc.Count, null);
        }
    }

    // Binds a WHERE condition, which must be an integer.
    public Code BindCond(Node n)
    {
        AggsOk = false;
        var x = Bind(n);
        if (Err.Length == 0 && x.IsText)
        {
            Mismatch(n);
        }
        return x.Code;
    }
}

public static class Plan
{
    static bool AddTable(Query q, Db db, string name)
    {
        int at = Tables.FindTable(db, name);
        if (at < 0)
        {
            q.Err = $"unknown table {name}";
            return false;
        }
        q.Tables.Add(at);
        q.Names.Add(name);
        return true;
    }

    // ---- access path ----

    // the conjuncts of a chain of AND, in source order
    static void Conjuncts(Node n, List<Node> output)
    {
        if (n.E is Binary { Op: Op.And } b)
        {
            Conjuncts(b.A, output);
            Conjuncts(b.B, output);
            return;
        }
        output.Add(n);
    }

    // Uses an index for "col = literal" when col is an indexed column of the first table.
    static bool TryIndex(Binder b, Query q, Node col, Node lit)
    {
        if (col.E is not Col c)
        {
            return false;
        }
        long keyInt = 0;
        var keyText = "";
        switch (lit.E)
        {
            case Num v:
                keyInt = v.Value;
                break;
            case Str s:
                keyText = s.Text;
                break;
            default:
                return false;
        }
        if (b.Resolve(c.Table, c.Name) is not ColPos { Slot: 0 } p)
        {
            return false;
        }
        int at = Tables.FindIndex(b.Table(0), p.Col);
        if (at < 0)
        {
            return false;
        }
        q.Access = new Access(true, at, p.Col, p.IsText, keyInt, keyText);
        return true;
    }

    static void ChooseAccess(Binder b, Query q, bool hasWhere, Node cond)
    {
        if (!hasWhere)
        {
            return;
        }
        var parts = new List<Node>();
        Conjuncts(cond, parts);
        foreach (var n in parts)
        {
            if (n.E is Binary { Op: Op.Eq } e && (TryIndex(b, q, e.A, e.B) || TryIndex(b, q, e.B, e.A)))
            {
                return;
            }
        }
    }

    // ---- statements ----

    static void PlanJoin(Binder b, Query q, int k, Join j)
    {
        int slot = k + 1;
        b.Visible = slot + 1;
        b.AggsOk = false;
        string lq = "", lc = "", rq = "", rc = "", rightText = "";
        if (j.Cond.E is Binary cond)
        {
            if (cond.A.E is Col l)
            {
                lq = l.Table;
                lc = l.Name;
            }
            if (cond.B.E is Col r)
            {
                rq = r.Table;
                rc = r.Name;
            }
            rightText = b.TextOf(cond.B);
        }
        if (b.Resolve(lq, lc) is not ColPos lp)
        {
            return;
        }
        if (b.Resolve(rq, rc) is not ColPos rp)
        {
            return;
        }
        var mine = lp;
        var other = rp;
        if (rp.Slot == slot && lp.Slot < slot)
        {
            mine = rp;
            other = lp;
        }
        else if (!(lp.Slot == slot && rp.Slot < slot))
        {
            b.Fail($"unknown column {rightText}");
            return;
        }
        if (mine.IsText != other.IsText)
        {
            b.Mismatch(j.Cond);
            return;
        }
        int index = Tables.FindIndex(b.Table(slot), mine.Col);
        q.Joins.Add(new JoinPlan(slot, mine.Col, other.Slot, other.Col, mine.IsText, index));
    }

    static void PlanOrder(Query q, Select s)
    {
        foreach (var o in s.Order)
        {
            int col;
            if (o.Name.Length == 0)
            {
                col = o.Position >= 1 && o.Position <= q.Outs.Count ? (int)o.Position - 1 : -1;
            }
            else
            {
                col = q.Outs.FindIndex(output => output.Name == o.Name);
            }
            if (col < 0)
            {
                q.Err = o.Name.Length == 0 ? $"unknown column {o.Position}" : $"unknown column {o.Name}";
                return;
            }
            q.Keys.Add(new SortKey(col, o.Desc));
        }
    }

    // Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
    public static Query PlanSelect(Db db, Select s, string src)
    {
        var q = new Query();
        if (!AddTable(q, db, s.Table))
        {
            return q;
        }
        foreach (var j in s.Joins)
        {
            if (!AddTable(q, db, j.Table))
            {
                return q;
            }
        }
        var b = new Binder(src, db, q);
        if (s.Star)
        {
            for (int slot = 0; slot < q.Tables.Count; slot++)
            {
                var t = db.Tables[q.Tables[slot]];
                for (int ci = 0; ci < t.Cols.Count; ci++)
                {
                    var c = t.Cols[ci];
                    var p = new ColPos(slot, ci, c.IsText);
                    q.Outs.Add(new OutCol($"{t.Name}.{c.Name}", p.Code(), p.IsText));
                }
            }
        }
        else
        {
            foreach (var it in s.Items)
            {
                b.AggsOk = true;
                var x = b.Bind(it.Expr);
                var name = it.Alias.Length == 0 ? it.Text : it.Alias;
                q.Outs.Add(new OutCol(name, x.Code, x.IsText));
            }
        }
        for (int k = 0; k < s.Joins.Count; k++)
        {
            if (b.Err.Length == 0)
            {
                PlanJoin(b, q, k, s.Joins[k]);
            }
        }
        b.Visible = q.Tables.Count;
        if (s.HasWhere)
        {
            q.HasFilter = true;
            q.Filter = b.BindCond(s.Cond);
        }
        foreach (var g in s.Group)
        {
            b.AggsOk = false;
            var x = b.Bind(g);
            q.Group.Add(x.Code);
            q.GroupText.Add(x.IsText);
        }
        if (b.Err.Length > 0)
        {
            q.Err = b.Err;
            return q;
        }
        q.Aggs = b.Aggs;
        b.Aggs = new();
        q.Grouped = q.Group.Count > 0 || q.Aggs.Count > 0;
        PlanOrder(q, s);
        if (q.Err.Length > 0)
        {
            return q;
        }
        q.HasLimit = s.HasLimit;
        q.Limit = s.Limit;
        ChooseAccess(b, q, s.HasWhere, s.Cond);
        return q;
    }

    // Plans UPDATE: Outs[i] is the new value of column SetCols[i].
    public static Query PlanUpdate(Db db, Update u, string src)
    {
        var q = new Query();
        if (!AddTable(q, db, u.Table))
        {
            return q;
        }
        var b = new Binder(src, db, q);
        var t = db.Tables[q.Tables[0]];
        foreach (var a in u.Sets)
        {
            int ci = Tables.ColIndex(t, a.Col);
            if (ci < 0)
            {
                b.Fail($"unknown column {a.Col}");
                break;
            }
            b.AggsOk = false;
            var x = b.Bind(a.Expr);
            if (b.Err.Length == 0 && x.IsText != t.Cols[ci].IsText)
            {
                b.Mismatch(a.Expr);
            }
            q.Outs.Add(new OutCol(a.Col, x.Code, x.IsText));
            q.SetCols.Add(ci);
        }
        if (u.HasWhere)
        {
            q.HasFilter = true;
            q.Filter = b.BindCond(u.Cond);
        }
        if (b.Err.Length > 0)
        {
            q.Err = b.Err;
            return q;
        }
        ChooseAccess(b, q, u.HasWhere, u.Cond);
        return q;
    }

    public static Query PlanDelete(Db db, Delete d, string src)
    {
        var q = new Query();
        if (!AddTable(q, db, d.Table))
        {
            return q;
        }
        var b = new Binder(src, db, q);
        if (d.HasWhere)
        {
            q.HasFilter = true;
            q.Filter = b.BindCond(d.Cond);
        }
        if (b.Err.Length > 0)
        {
            q.Err = b.Err;
            return q;
        }
        ChooseAccess(b, q, d.HasWhere, d.Cond);
        return q;
    }

    // The lines EXPLAIN prints.
    public static List<string> Explain(Db db, Query q)
    {
        var lines = new List<string>();
        var t = db.Tables[q.Tables[0]];
        if (q.Access.UseIndex)
        {
            var value = q.Access.IsText ? $"'{q.Access.KeyText}'" : q.Access.KeyInt.ToString();
            lines.Add($"index {t.Name}.{t.Cols[q.Access.Col].Name} = {value}");
        }
        else
        {
            lines.Add($"scan {t.Name}");
        }
        foreach (var j in q.Joins)
        {
            var jt = db.Tables[q.Tables[j.Slot]];
            var how = j.Index >= 0 ? "index" : "hash";
            lines.Add($"join {jt.Name} by {how} {jt.Name}.{jt.Cols[j.Col].Name}");
        }
        if (q.HasFilter)
        {
            lines.Add("filter");
        }
        if (q.Group.Count > 0)
        {
            lines.Add($"group by {q.Group.Count} columns");
        }
        else if (q.Aggs.Count > 0)
        {
            lines.Add("aggregate");
        }
        if (q.Keys.Count > 0)
        {
            lines.Add($"sort by {q.Keys.Count} keys");
        }
        if (q.HasLimit)
        {
            lines.Add($"limit {q.Limit}");
        }
        return lines;
    }
}
