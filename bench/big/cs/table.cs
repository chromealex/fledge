// Tables stored column by column, with indexes from a key to the ascending rows that hold it.
namespace Minidb;

public sealed class Column(string name, bool isText)
{
    public readonly string Name = name;
    public readonly bool IsText = isText;
    public readonly List<long> Ints = new();     // used when the column holds integers
    public readonly List<string> Texts = new();  // used when it holds text
}

// An index maps a key to the ascending list of live rows with that key.
public sealed class Index(int col, bool isText)
{
    public readonly int Col = col;
    public readonly bool IsText = isText;
    public readonly Dictionary<long, List<int>> ByInt = new();
    public readonly Dictionary<string, List<int>> ByText = new();
}

public sealed class Table(string name)
{
    public readonly string Name = name;
    public readonly List<Column> Cols = new();
    public readonly List<bool> Dead = new(); // one flag per row number
    public int Live;                         // number of rows that are not dead
    public readonly List<Index> Indexes = new();
}

public sealed class Db
{
    public readonly List<Table> Tables = new();
}

public static class Tables
{
    static readonly List<int> NoRows = new();

    public static void AddColumn(Table t, string name, bool isText) => t.Cols.Add(new Column(name, isText));

    // position of a table in the database, -1 if there is none
    public static int FindTable(Db db, string name) => db.Tables.FindIndex(t => t.Name == name);

    // position of a column, -1 if there is none
    public static int ColIndex(Table t, string name) => t.Cols.FindIndex(c => c.Name == name);

    public static long GetInt(Table t, int row, int col) => t.Cols[col].Ints[row];

    public static string GetText(Table t, int row, int col) => t.Cols[col].Texts[row];

    // all live row numbers, ascending
    public static List<int> LiveRows(Table t)
    {
        var rows = new List<int>();
        for (int r = 0; r < t.Dead.Count; r++)
        {
            if (!t.Dead[r])
            {
                rows.Add(r);
            }
        }
        return rows;
    }

    // Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
    public static int AddRow(Table t, long[] ints, string[] texts)
    {
        int row = t.Dead.Count;
        for (int i = 0; i < t.Cols.Count; i++)
        {
            var c = t.Cols[i];
            if (c.IsText)
            {
                c.Texts.Add(texts[i]);
            }
            else
            {
                c.Ints.Add(ints[i]);
            }
        }
        t.Dead.Add(false);
        t.Live++;
        foreach (var ix in t.Indexes)
        {
            IndexAdd(t.Cols, ix, row);
        }
        return row;
    }

    // ---- sorted row lists ----

    // first position in the ascending list whose value is >= row
    static int LowerBound(List<int> list, int row)
    {
        int lo = 0, hi = list.Count;
        while (lo < hi)
        {
            int mid = (lo + hi) / 2;
            if (list[mid] < row)
            {
                lo = mid + 1;
            }
            else
            {
                hi = mid;
            }
        }
        return lo;
    }

    static void InsertSorted(List<int> list, int row)
    {
        int n = list.Count;
        if (n == 0 || list[n - 1] < row)
        {
            list.Add(row);
            return;
        }
        list.Insert(LowerBound(list, row), row);
    }

    // removes row from the list; returns the new length
    static int RemoveSorted(List<int> list, int row)
    {
        int at = LowerBound(list, row);
        if (at >= list.Count || list[at] != row)
        {
            return list.Count;
        }
        list.RemoveAt(at);
        return list.Count;
    }

    // ---- indexes ----

    // position of the index on a column in t.Indexes, -1 if there is none
    public static int FindIndex(Table t, int col) => t.Indexes.FindIndex(ix => ix.Col == col);

    static void IndexAdd(List<Column> cols, Index ix, int row)
    {
        var c = cols[ix.Col];
        if (ix.IsText)
        {
            var k = c.Texts[row];
            if (ix.ByText.TryGetValue(k, out var list))
            {
                InsertSorted(list, row);
            }
            else
            {
                ix.ByText[k] = new List<int> { row };
            }
        }
        else
        {
            long k = c.Ints[row];
            if (ix.ByInt.TryGetValue(k, out var list))
            {
                InsertSorted(list, row);
            }
            else
            {
                ix.ByInt[k] = new List<int> { row };
            }
        }
    }

    static void IndexRemove(List<Column> cols, Index ix, int row)
    {
        var c = cols[ix.Col];
        if (ix.IsText)
        {
            var k = c.Texts[row];
            if (ix.ByText.TryGetValue(k, out var list) && RemoveSorted(list, row) == 0)
            {
                ix.ByText.Remove(k);
            }
        }
        else
        {
            long k = c.Ints[row];
            if (ix.ByInt.TryGetValue(k, out var list) && RemoveSorted(list, row) == 0)
            {
                ix.ByInt.Remove(k);
            }
        }
    }

    // An index over the live rows of a column. Also used as the temporary hash table of a join.
    public static Index BuildIndex(Table t, int col)
    {
        var ix = new Index(col, t.Cols[col].IsText);
        for (int r = 0; r < t.Dead.Count; r++)
        {
            if (!t.Dead[r])
            {
                IndexAdd(t.Cols, ix, r);
            }
        }
        return ix;
    }

    // Creates an index on a column; false if the column already has one.
    public static bool CreateIndex(Table t, int col)
    {
        if (FindIndex(t, col) >= 0)
        {
            return false;
        }
        t.Indexes.Add(BuildIndex(t, col));
        return true;
    }

    // The rows of an integer key; an empty list if there are none. The caller must not change it.
    public static List<int> RowsOfInt(Index ix, long key) => ix.ByInt.TryGetValue(key, out var list) ? list : NoRows;

    public static List<int> RowsOfText(Index ix, string key) => ix.ByText.TryGetValue(key, out var list) ? list : NoRows;

    // ---- changes ----

    public static void SetInt(Table t, int row, int col, long v)
    {
        if (t.Cols[col].Ints[row] == v)
        {
            return;
        }
        int at = FindIndex(t, col);
        if (at >= 0)
        {
            IndexRemove(t.Cols, t.Indexes[at], row);
        }
        t.Cols[col].Ints[row] = v;
        if (at >= 0)
        {
            IndexAdd(t.Cols, t.Indexes[at], row);
        }
    }

    public static void SetText(Table t, int row, int col, string v)
    {
        if (t.Cols[col].Texts[row] == v)
        {
            return;
        }
        int at = FindIndex(t, col);
        if (at >= 0)
        {
            IndexRemove(t.Cols, t.Indexes[at], row);
        }
        t.Cols[col].Texts[row] = v;
        if (at >= 0)
        {
            IndexAdd(t.Cols, t.Indexes[at], row);
        }
    }

    // Marks a row dead and takes it out of every index.
    public static void DeleteRow(Table t, int row)
    {
        if (t.Dead[row])
        {
            return;
        }
        foreach (var ix in t.Indexes)
        {
            IndexRemove(t.Cols, ix, row);
        }
        t.Dead[row] = true;
        t.Live--;
    }
}
