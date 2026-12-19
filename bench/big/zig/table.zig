//! Tables stored column by column, with indexes from a key to the ascending rows that hold it.
const std = @import("std");
const Allocator = std.mem.Allocator;

pub const Rows = std.ArrayList(usize);

pub const Column = struct {
    name: []const u8,
    is_text: bool,
    ints: std.ArrayList(i64) = .empty, // used when the column holds integers
    texts: std.ArrayList([]const u8) = .empty, // used when it holds text
};

/// An index maps a key to the ascending list of live rows with that key.
pub const Index = struct {
    col: usize,
    is_text: bool,
    by_int: std.AutoHashMapUnmanaged(i64, Rows) = .empty,
    by_text: std.StringHashMapUnmanaged(Rows) = .empty,

    /// The rows of a key; an empty list if there are none.
    pub fn rowsOfInt(ix: *const Index, key: i64) []const usize {
        return if (ix.by_int.getPtr(key)) |list| list.items else &.{};
    }

    pub fn rowsOfText(ix: *const Index, key: []const u8) []const usize {
        return if (ix.by_text.getPtr(key)) |list| list.items else &.{};
    }
};

pub const Table = struct {
    name: []const u8,
    cols: std.ArrayList(Column) = .empty,
    dead: std.ArrayList(bool) = .empty, // one flag per row number
    live: i32 = 0, // number of rows that are not dead
    indexes: std.ArrayList(Index) = .empty,
};

/// The database. Its lists and maps use gpa; the texts it stores live in strings until the end.
pub const Db = struct {
    gpa: Allocator,
    strings: std.heap.ArenaAllocator,
    tables: std.ArrayList(Table) = .empty,

    pub fn init(gpa: Allocator) Db {
        return .{ .gpa = gpa, .strings = .init(gpa) };
    }

    /// position of a table in the database
    pub fn findTable(db: *const Db, name: []const u8) ?usize {
        for (db.tables.items, 0..) |t, i| {
            if (std.mem.eql(u8, t.name, name)) return i;
        }
        return null;
    }
};

pub fn addColumn(gpa: Allocator, t: *Table, name: []const u8, is_text: bool) !void {
    try t.cols.append(gpa, .{ .name = name, .is_text = is_text });
}

/// position of a column
pub fn colIndex(t: *const Table, name: []const u8) ?usize {
    for (t.cols.items, 0..) |c, i| {
        if (std.mem.eql(u8, c.name, name)) return i;
    }
    return null;
}

pub fn getInt(t: *const Table, row: usize, col: usize) i64 {
    return t.cols.items[col].ints.items[row];
}

pub fn getText(t: *const Table, row: usize, col: usize) []const u8 {
    return t.cols.items[col].texts.items[row];
}

/// all live row numbers, ascending
pub fn liveRows(a: Allocator, t: *const Table) ![]usize {
    var rows: Rows = .empty;
    for (t.dead.items, 0..) |dead, r| {
        if (!dead) try rows.append(a, r);
    }
    return rows.items;
}

/// Appends a row. ints[i] is used for integer columns, texts[i] (copied) for text columns.
pub fn addRow(db: *Db, t: *Table, ints: []const i64, texts: []const []const u8) !usize {
    const row = t.dead.items.len;
    for (t.cols.items, 0..) |*c, i| {
        if (c.is_text) {
            try c.texts.append(db.gpa, try db.strings.allocator().dupe(u8, texts[i]));
        } else {
            try c.ints.append(db.gpa, ints[i]);
        }
    }
    try t.dead.append(db.gpa, false);
    t.live += 1;
    for (t.indexes.items) |*ix| try indexAdd(db.gpa, t.cols.items, ix, row);
    return row;
}

// ---- sorted row lists ----

/// first position in the ascending list whose value is >= row
fn lowerBound(list: []const usize, row: usize) usize {
    var lo: usize = 0;
    var hi = list.len;
    while (lo < hi) {
        const mid = (lo + hi) / 2;
        if (list[mid] < row) lo = mid + 1 else hi = mid;
    }
    return lo;
}

fn insertSorted(gpa: Allocator, list: *Rows, row: usize) !void {
    const n = list.items.len;
    if (n == 0 or list.items[n - 1] < row) return list.append(gpa, row);
    try list.insert(gpa, lowerBound(list.items, row), row);
}

/// removes row from the list; returns the new length
fn removeSorted(list: *Rows, row: usize) usize {
    const at = lowerBound(list.items, row);
    if (at >= list.items.len or list.items[at] != row) return list.items.len;
    _ = list.orderedRemove(at);
    return list.items.len;
}

// ---- indexes ----

/// position of the index on a column in t.indexes
pub fn findIndex(t: *const Table, col: usize) ?usize {
    for (t.indexes.items, 0..) |ix, i| {
        if (ix.col == col) return i;
    }
    return null;
}

fn indexAdd(gpa: Allocator, cols: []const Column, ix: *Index, row: usize) !void {
    const c = &cols[ix.col];
    const list = if (ix.is_text) blk: {
        const e = try ix.by_text.getOrPut(gpa, c.texts.items[row]);
        if (!e.found_existing) e.value_ptr.* = .empty;
        break :blk e.value_ptr;
    } else blk: {
        const e = try ix.by_int.getOrPut(gpa, c.ints.items[row]);
        if (!e.found_existing) e.value_ptr.* = .empty;
        break :blk e.value_ptr;
    };
    try insertSorted(gpa, list, row);
}

fn indexRemove(gpa: Allocator, cols: []const Column, ix: *Index, row: usize) void {
    const c = &cols[ix.col];
    if (ix.is_text) {
        const k = c.texts.items[row];
        if (ix.by_text.getPtr(k)) |list| {
            if (removeSorted(list, row) == 0) {
                list.deinit(gpa);
                _ = ix.by_text.remove(k);
            }
        }
    } else {
        const k = c.ints.items[row];
        if (ix.by_int.getPtr(k)) |list| {
            if (removeSorted(list, row) == 0) {
                list.deinit(gpa);
                _ = ix.by_int.remove(k);
            }
        }
    }
}

/// An index over the live rows of a column, its lists made with a.
/// Also used as the temporary hash table of a join.
pub fn buildIndex(a: Allocator, t: *const Table, col: usize) !Index {
    var ix: Index = .{ .col = col, .is_text = t.cols.items[col].is_text };
    for (t.dead.items, 0..) |dead, r| {
        if (!dead) try indexAdd(a, t.cols.items, &ix, r);
    }
    return ix;
}

/// Creates an index on a column; false if the column already has one.
pub fn createIndex(gpa: Allocator, t: *Table, col: usize) !bool {
    if (findIndex(t, col) != null) return false;
    try t.indexes.append(gpa, try buildIndex(gpa, t, col));
    return true;
}

// ---- changes ----

pub fn setInt(gpa: Allocator, t: *Table, row: usize, col: usize, v: i64) !void {
    if (t.cols.items[col].ints.items[row] == v) return;
    const at = findIndex(t, col);
    if (at) |i| indexRemove(gpa, t.cols.items, &t.indexes.items[i], row);
    t.cols.items[col].ints.items[row] = v;
    if (at) |i| try indexAdd(gpa, t.cols.items, &t.indexes.items[i], row);
}

pub fn setText(db: *Db, t: *Table, row: usize, col: usize, v: []const u8) !void {
    if (std.mem.eql(u8, t.cols.items[col].texts.items[row], v)) return;
    const at = findIndex(t, col);
    if (at) |i| indexRemove(db.gpa, t.cols.items, &t.indexes.items[i], row);
    t.cols.items[col].texts.items[row] = try db.strings.allocator().dupe(u8, v);
    if (at) |i| try indexAdd(db.gpa, t.cols.items, &t.indexes.items[i], row);
}

/// Marks a row dead and takes it out of every index.
pub fn deleteRow(gpa: Allocator, t: *Table, row: usize) void {
    if (t.dead.items[row]) return;
    for (t.indexes.items) |*ix| indexRemove(gpa, t.cols.items, ix, row);
    t.dead.items[row] = true;
    t.live -= 1;
}
