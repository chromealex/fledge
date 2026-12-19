// Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
using System.Text;

namespace Minidb;

// The result of one statement.
public sealed class Result
{
    public string Err = "";    // "" when the statement worked
    public bool IsTable;       // SELECT: names, columns and order are set; else lines
    public List<string> Lines = new();
    public List<string> Names = new();
    public List<bool> IsText = new();
    public List<List<long>> Ints = new();     // per output column, used for integer columns
    public List<List<string>> Texts = new();  // per output column, used for text columns
    public List<int> Order = new();           // the rows of the result, after ORDER BY and LIMIT

    public int RowCount => Order.Count;
}

// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
sealed class Ctx(Table[] tables, List<int> rows)
{
    public readonly Table[] Tables = tables;
    public readonly List<int> Rows = rows; // combinations, one row number per table, one after the other
    public int? Base = 0;                  // where the current combination starts in Rows
    public long[] Aggs = [];
    public int AggBase;
}

public static class Exec
{
    static Result Error(string msg) => new() { Err = msg };

    static Result Message(string line)
    {
        var r = new Result();
        r.Lines.Add(line);
        return r;
    }

    // ---- expressions ----

    static long Flag(bool b) => b ? 1 : 0;

    static long Compute(int op, long a, long b) => op switch
    {
        Op.Add => a + b,
        Op.Sub => a - b,
        Op.Mul => a * b,
        Op.Div => b == 0 ? 0 : a / b,
        _ => b == 0 ? 0 : a % b,
    };

    static long TestCmp(int op, int c) => op switch
    {
        Op.Eq => Flag(c == 0),
        Op.Ne => Flag(c != 0),
        Op.Lt => Flag(c < 0),
        Op.Le => Flag(c <= 0),
        Op.Gt => Flag(c > 0),
        _ => Flag(c >= 0),
    };

    static long EvalInt(Code c, Ctx x) => c switch
    {
        IntLit v => v.Value,
        IntCol k => x.Base is int b ? x.Tables[k.Slot].Cols[k.Col].Ints[x.Rows[b + k.Slot]] : 0,
        AggVal a => x.Aggs[x.AggBase + a.Index],
        Neg n => -EvalInt(n.A, x),
        NotCode n => Flag(EvalInt(n.A, x) == 0),
        AndCode n => Flag(EvalInt(n.A, x) != 0 && EvalInt(n.B, x) != 0),
        OrCode n => Flag(EvalInt(n.A, x) != 0 || EvalInt(n.B, x) != 0),
        Arith n => Compute(n.Op, EvalInt(n.A, x), EvalInt(n.B, x)),
        CmpInt n => TestCmp(n.Op, EvalInt(n.A, x).CompareTo(EvalInt(n.B, x))),
        CmpText n => TestCmp(n.Op, string.CompareOrdinal(EvalText(n.A, x), EvalText(n.B, x))),
        ContainsCode n => Flag(EvalText(n.A, x).Contains(EvalText(n.B, x), StringComparison.Ordinal)),
        StartsCode n => Flag(EvalText(n.A, x).StartsWith(EvalText(n.B, x), StringComparison.Ordinal)),
        _ => 0,
    };

    static string EvalText(Code c, Ctx x) => c switch
    {
        TextLit s => s.Text,
        TextCol k => x.Base is int b ? x.Tables[k.Slot].Cols[k.Col].Texts[x.Rows[b + k.Slot]] : "",
        _ => "",
    };

    // ---- rows ----

    // rows of the first table: the rows of the chosen index key, or all live rows
    static List<int> Candidates(Db db, Query q)
    {
        var t = db.Tables[q.Tables[0]];
        if (!q.Access.UseIndex)
        {
            return Tables.LiveRows(t);
        }
        var ix = t.Indexes[q.Access.Index];
        if (q.Access.IsText)
        {
            return new List<int>(Tables.RowsOfText(ix, q.Access.KeyText));
        }
        return new List<int>(Tables.RowsOfInt(ix, q.Access.KeyInt));
    }

    static Ctx NewCtx(Db db, Query q, List<int> rows) => new(q.Tables.Select(at => db.Tables[at]).ToArray(), rows);

    // Extends every combination of width w by the matching rows of the joined table.
    static List<int> Join(Db db, Query q, List<int> rows, int w, JoinPlan j)
    {
        var t = db.Tables[q.Tables[j.Slot]];
        // built even when the table has an index, as the Fledge version does
        var built = Tables.BuildIndex(t, j.Col);
        var ix = j.Index >= 0 ? t.Indexes[j.Index] : built;
        var other = db.Tables[q.Tables[j.OtherSlot]].Cols[j.OtherCol];
        var output = new List<int>();
        int n = rows.Count / w;
        for (int c = 0; c < n; c++)
        {
            int b = c * w;
            int row = rows[b + j.OtherSlot];
            var matches = j.IsText ? Tables.RowsOfText(ix, other.Texts[row]) : Tables.RowsOfInt(ix, other.Ints[row]);
            foreach (var m in matches)
            {
                for (int k = b; k < b + w; k++)
                {
                    output.Add(rows[k]);
                }
                output.Add(m);
            }
        }
        return output;
    }

    // Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
    static List<int> MatchingRows(Db db, Query q)
    {
        var rows = Candidates(db, q);
        if (!q.HasFilter)
        {
            return rows;
        }
        var x = NewCtx(db, q, rows);
        var output = new List<int>();
        for (int i = 0; i < rows.Count; i++)
        {
            x.Base = i;
            if (EvalInt(q.Filter, x) != 0)
            {
                output.Add(rows[i]);
            }
        }
        return output;
    }

    // ---- SELECT ----

    static void AddColumns(Query q, Result r)
    {
        r.IsTable = true;
        foreach (var o in q.Outs)
        {
            r.Names.Add(o.Name);
            r.IsText.Add(o.IsText);
            r.Ints.Add(new List<long>());
            r.Texts.Add(new List<string>());
        }
    }

    static void EmitRow(Query q, Result r, Ctx x)
    {
        for (int i = 0; i < q.Outs.Count; i++)
        {
            var o = q.Outs[i];
            if (o.IsText)
            {
                r.Texts[i].Add(EvalText(o.Code, x));
            }
            else
            {
                r.Ints[i].Add(EvalInt(o.Code, x));
            }
        }
    }

    // the GROUP BY values of the current combination as one text
    static string GroupKey(Query q, Ctx x)
    {
        var key = new StringBuilder();
        for (int i = 0; i < q.Group.Count; i++)
        {
            if (q.GroupText[i])
            {
                var s = EvalText(q.Group[i], x);
                key.Append(s.Length).Append(':').Append(s).Append(';');
            }
            else
            {
                key.Append(EvalInt(q.Group[i], x)).Append(';');
            }
        }
        return key.ToString();
    }

    // Groups the combinations at bases and emits one output row per group; returns the number of groups.
    static int Grouped(Query q, Result r, Ctx x, List<int> bases)
    {
        int na = q.Aggs.Count;
        var firsts = new List<int?>();
        var ids = new Dictionary<string, int>();
        var cnt = new List<long>();
        var total = new List<long>();
        var low = new List<long>();
        var high = new List<long>();
        void Grow()
        {
            foreach (var v in new[] { cnt, total, low, high })
            {
                for (int i = 0; i < na; i++)
                {
                    v.Add(0);
                }
            }
        }
        if (q.Group.Count == 0)
        {
            firsts.Add(bases.Count > 0 ? bases[0] : null);
            Grow();
        }
        foreach (var b in bases)
        {
            x.Base = b;
            int g = 0;
            if (q.Group.Count > 0)
            {
                var key = GroupKey(q, x);
                if (!ids.TryGetValue(key, out g))
                {
                    g = firsts.Count;
                    ids[key] = g;
                    firsts.Add(b);
                    Grow();
                }
            }
            for (int a = 0; a < na; a++)
            {
                var spec = q.Aggs[a];
                int at = g * na + a;
                cnt[at]++;
                if (spec.Func != AggFunc.Count)
                {
                    long v = EvalInt(spec.Arg, x);
                    total[at] += v;
                    if (cnt[at] == 1 || v < low[at])
                    {
                        low[at] = v;
                    }
                    if (cnt[at] == 1 || v > high[at])
                    {
                        high[at] = v;
                    }
                }
            }
        }
        var values = new long[cnt.Count];
        for (int at = 0; at < cnt.Count; at++)
        {
            values[at] = q.Aggs[at % na].Func switch
            {
                AggFunc.Count => cnt[at],
                AggFunc.Sum => total[at],
                AggFunc.Min => low[at],
                AggFunc.Max => high[at],
                _ => cnt[at] > 0 ? total[at] / cnt[at] : 0,
            };
        }
        x.Aggs = values;
        for (int g = 0; g < firsts.Count; g++)
        {
            x.Base = firsts[g];
            x.AggBase = g * na;
            EmitRow(q, r, x);
        }
        return firsts.Count;
    }

    // the order of output rows a and b by the sort keys (negative when a comes first)
    static int CompareRows(Result r, List<SortKey> keys, int a, int b)
    {
        foreach (var k in keys)
        {
            int c = r.IsText[k.Col]
                ? string.CompareOrdinal(r.Texts[k.Col][a], r.Texts[k.Col][b])
                : r.Ints[k.Col][a].CompareTo(r.Ints[k.Col][b]);
            if (c != 0)
            {
                return k.Desc ? -c : c;
            }
        }
        return 0;
    }

    public static Result RunSelect(Db db, Query q)
    {
        var r = new Result();
        AddColumns(q, r);
        var rows = Candidates(db, q);
        int w = 1;
        foreach (var j in q.Joins)
        {
            rows = Join(db, q, rows, w, j);
            w++;
        }
        var x = NewCtx(db, q, rows);
        var bases = new List<int>();
        for (int c = 0; c < rows.Count / w; c++)
        {
            x.Base = c * w;
            if (!q.HasFilter || EvalInt(q.Filter, x) != 0)
            {
                bases.Add(c * w);
            }
        }
        int n;
        if (q.Grouped)
        {
            n = Grouped(q, r, x, bases);
        }
        else
        {
            foreach (var b in bases)
            {
                x.Base = b;
                EmitRow(q, r, x);
            }
            n = bases.Count;
        }
        var order = Enumerable.Range(0, n).ToList();
        if (q.Keys.Count > 0)
        {
            // List.Sort is not stable: equal rows keep their order by the row number
            order.Sort((a, b) =>
            {
                int c = CompareRows(r, q.Keys, a, b);
                return c != 0 ? c : a.CompareTo(b);
            });
        }
        if (q.HasLimit && n > q.Limit)
        {
            order.RemoveRange((int)Math.Max(q.Limit, 0), n - (int)Math.Max(q.Limit, 0));
        }
        r.Order = order;
        return r;
    }

    // ---- changes ----

    static Result InsertRow(Db db, Insert ins, string src)
    {
        int at = Tables.FindTable(db, ins.Table);
        if (at < 0)
        {
            return Error($"unknown table {ins.Table}");
        }
        var t = db.Tables[at];
        int n = t.Cols.Count;
        if (ins.Values.Count != n)
        {
            return Error("wrong number of values");
        }
        var ints = new long[n];
        var texts = new string[n];
        Array.Fill(texts, "");
        for (int i = 0; i < n; i++)
        {
            var v = ins.Values[i];
            bool ok;
            switch (v.E)
            {
                case Num k:
                    ints[i] = k.Value;
                    ok = !t.Cols[i].IsText;
                    break;
                case Str s:
                    texts[i] = s.Text;
                    ok = t.Cols[i].IsText;
                    break;
                default:
                    ok = false;
                    break;
            }
            if (!ok)
            {
                return Error($"type mismatch in {src[v.Start..v.End]}");
            }
        }
        Tables.AddRow(t, ints, texts);
        return Message("(1 rows inserted)");
    }

    static Result UpdateRows(Db db, Query q)
    {
        var rows = MatchingRows(db, q);
        int ns = q.Outs.Count;
        var ints = new long[ns];
        var texts = new string[ns];
        foreach (var row in rows)
        {
            // all new values from the old row first
            var x = NewCtx(db, q, [row]);
            for (int i = 0; i < ns; i++)
            {
                var o = q.Outs[i];
                if (o.IsText)
                {
                    texts[i] = EvalText(o.Code, x);
                }
                else
                {
                    ints[i] = EvalInt(o.Code, x);
                }
            }
            var t = db.Tables[q.Tables[0]];
            for (int i = 0; i < ns; i++)
            {
                if (q.Outs[i].IsText)
                {
                    Tables.SetText(t, row, q.SetCols[i], texts[i]);
                }
                else
                {
                    Tables.SetInt(t, row, q.SetCols[i], ints[i]);
                }
            }
        }
        return Message($"({rows.Count} rows updated)");
    }

    static Result DeleteRows(Db db, Query q)
    {
        var rows = MatchingRows(db, q);
        var t = db.Tables[q.Tables[0]];
        foreach (var row in rows)
        {
            Tables.DeleteRow(t, row);
        }
        return Message($"({rows.Count} rows deleted)");
    }

    static Result MakeIndex(Db db, CreateIndex c)
    {
        int at = Tables.FindTable(db, c.Table);
        if (at < 0)
        {
            return Error($"unknown table {c.Table}");
        }
        var t = db.Tables[at];
        int col = Tables.ColIndex(t, c.Col);
        if (col < 0)
        {
            return Error($"unknown column {c.Col}");
        }
        if (!Tables.CreateIndex(t, col))
        {
            return Error("duplicate index");
        }
        return Message("(index created)");
    }

    // Parses, plans and runs one statement.
    public static Result Execute(Db db, string src)
    {
        var parsed = Parser.Parse(src);
        if (parsed.Err.Length > 0)
        {
            return Error(parsed.Err);
        }
        switch (parsed.Stmt)
        {
            case SelectStmt s:
                {
                    var q = Plan.PlanSelect(db, s.S, src);
                    return q.Err.Length > 0 ? Error(q.Err) : RunSelect(db, q);
                }
            case ExplainStmt s:
                {
                    var q = Plan.PlanSelect(db, s.S, src);
                    return q.Err.Length > 0 ? Error(q.Err) : new Result { Lines = Plan.Explain(db, q) };
                }
            case InsertStmt i:
                return InsertRow(db, i.I, src);
            case UpdateStmt u:
                {
                    var q = Plan.PlanUpdate(db, u.U, src);
                    return q.Err.Length > 0 ? Error(q.Err) : UpdateRows(db, q);
                }
            case DeleteStmt d:
                {
                    var q = Plan.PlanDelete(db, d.D, src);
                    return q.Err.Length > 0 ? Error(q.Err) : DeleteRows(db, q);
                }
            case IndexStmt c:
                return MakeIndex(db, c.C);
            default:
                return Error("empty statement");
        }
    }
}
