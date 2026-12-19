// Tables stored column by column, with indexes from a key to the ascending rows that hold it.
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

final class Column {
    final String name;
    final boolean isText;
    final List<Long> ints = new ArrayList<>();    // used when the column holds integers
    final List<String> texts = new ArrayList<>(); // used when it holds text

    Column(String name, boolean isText) {
        this.name = name;
        this.isText = isText;
    }
}

// An index maps a key to the ascending list of live rows with that key.
final class Index {
    final int col;
    final boolean isText;
    final Map<Long, List<Integer>> byInt = new HashMap<>();
    final Map<String, List<Integer>> byText = new HashMap<>();

    Index(int col, boolean isText) {
        this.col = col;
        this.isText = isText;
    }
}

final class Table {
    final String name;
    final List<Column> cols = new ArrayList<>();
    final List<Boolean> dead = new ArrayList<>(); // one flag per row number
    int live;                                     // number of rows that are not dead
    final List<Index> indexes = new ArrayList<>();

    Table(String name) {
        this.name = name;
    }
}

final class Db {
    final List<Table> tables = new ArrayList<>();
}

final class Tables {
    private Tables() {}

    static void addColumn(Table t, String name, boolean isText) {
        t.cols.add(new Column(name, isText));
    }

    // position of a table in the database, -1 if there is none
    static int findTable(Db db, String name) {
        for (int i = 0; i < db.tables.size(); i++) {
            if (db.tables.get(i).name.equals(name)) {
                return i;
            }
        }
        return -1;
    }

    // position of a column, -1 if there is none
    static int colIndex(Table t, String name) {
        for (int i = 0; i < t.cols.size(); i++) {
            if (t.cols.get(i).name.equals(name)) {
                return i;
            }
        }
        return -1;
    }

    static long getInt(Table t, int row, int col) {
        return t.cols.get(col).ints.get(row);
    }

    static String getText(Table t, int row, int col) {
        return t.cols.get(col).texts.get(row);
    }

    // all live row numbers, ascending
    static List<Integer> liveRows(Table t) {
        List<Integer> rows = new ArrayList<>();
        for (int r = 0; r < t.dead.size(); r++) {
            if (!t.dead.get(r)) {
                rows.add(r);
            }
        }
        return rows;
    }

    // Appends a row. ints[i] is used for integer columns, texts[i] for text columns.
    static int addRow(Table t, long[] ints, String[] texts) {
        int row = t.dead.size();
        for (int i = 0; i < t.cols.size(); i++) {
            Column c = t.cols.get(i);
            if (c.isText) {
                c.texts.add(texts[i]);
            } else {
                c.ints.add(ints[i]);
            }
        }
        t.dead.add(false);
        t.live++;
        for (Index ix : t.indexes) {
            indexAdd(t.cols, ix, row);
        }
        return row;
    }

    // ---- sorted row lists ----

    // first position in the ascending list whose value is >= row
    private static int lowerBound(List<Integer> list, int row) {
        int lo = 0, hi = list.size();
        while (lo < hi) {
            int mid = (lo + hi) / 2;
            if (list.get(mid) < row) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        return lo;
    }

    private static void insertSorted(List<Integer> list, int row) {
        int n = list.size();
        if (n == 0 || list.get(n - 1) < row) {
            list.add(row);
            return;
        }
        list.add(lowerBound(list, row), row);
    }

    // removes row from the list; returns the new length
    private static int removeSorted(List<Integer> list, int row) {
        int at = lowerBound(list, row);
        if (at >= list.size() || list.get(at) != row) {
            return list.size();
        }
        list.remove(at);
        return list.size();
    }

    // ---- indexes ----

    // position of the index on a column in t.indexes, -1 if there is none
    static int findIndex(Table t, int col) {
        for (int i = 0; i < t.indexes.size(); i++) {
            if (t.indexes.get(i).col == col) {
                return i;
            }
        }
        return -1;
    }

    private static void indexAdd(List<Column> cols, Index ix, int row) {
        Column c = cols.get(ix.col);
        if (ix.isText) {
            insertSorted(ix.byText.computeIfAbsent(c.texts.get(row), k -> new ArrayList<>()), row);
        } else {
            insertSorted(ix.byInt.computeIfAbsent(c.ints.get(row), k -> new ArrayList<>()), row);
        }
    }

    private static void indexRemove(List<Column> cols, Index ix, int row) {
        Column c = cols.get(ix.col);
        if (ix.isText) {
            String k = c.texts.get(row);
            List<Integer> list = ix.byText.get(k);
            if (list != null && removeSorted(list, row) == 0) {
                ix.byText.remove(k);
            }
        } else {
            long k = c.ints.get(row);
            List<Integer> list = ix.byInt.get(k);
            if (list != null && removeSorted(list, row) == 0) {
                ix.byInt.remove(k);
            }
        }
    }

    // An index over the live rows of a column. Also used as the temporary hash table of a join.
    static Index buildIndex(Table t, int col) {
        Index ix = new Index(col, t.cols.get(col).isText);
        for (int r = 0; r < t.dead.size(); r++) {
            if (!t.dead.get(r)) {
                indexAdd(t.cols, ix, r);
            }
        }
        return ix;
    }

    // Creates an index on a column; false if the column already has one.
    static boolean createIndex(Table t, int col) {
        if (findIndex(t, col) >= 0) {
            return false;
        }
        t.indexes.add(buildIndex(t, col));
        return true;
    }

    // The rows of an integer key; an empty list if there are none.
    static List<Integer> rowsOfInt(Index ix, long key) {
        return ix.byInt.getOrDefault(key, List.of());
    }

    static List<Integer> rowsOfText(Index ix, String key) {
        return ix.byText.getOrDefault(key, List.of());
    }

    // ---- changes ----

    static void setInt(Table t, int row, int col, long v) {
        if (t.cols.get(col).ints.get(row) == v) {
            return;
        }
        int at = findIndex(t, col);
        if (at >= 0) {
            indexRemove(t.cols, t.indexes.get(at), row);
        }
        t.cols.get(col).ints.set(row, v);
        if (at >= 0) {
            indexAdd(t.cols, t.indexes.get(at), row);
        }
    }

    static void setText(Table t, int row, int col, String v) {
        if (t.cols.get(col).texts.get(row).equals(v)) {
            return;
        }
        int at = findIndex(t, col);
        if (at >= 0) {
            indexRemove(t.cols, t.indexes.get(at), row);
        }
        t.cols.get(col).texts.set(row, v);
        if (at >= 0) {
            indexAdd(t.cols, t.indexes.get(at), row);
        }
    }

    // Marks a row dead and takes it out of every index.
    static void deleteRow(Table t, int row) {
        if (t.dead.get(row)) {
            return;
        }
        for (Index ix : t.indexes) {
            indexRemove(t.cols, ix, row);
        }
        t.dead.set(row, true);
        t.live--;
    }
}
