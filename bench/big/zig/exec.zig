//! Runs statements: evaluates expressions, joins, filters, groups, sorts and changes tables.
//! Results and everything temporary live in the arena of the statement; table changes use the database.
const std = @import("std");
const ast = @import("ast.zig");
const parser = @import("parser.zig");
const plan = @import("plan.zig");
const table = @import("table.zig");
const Code = plan.Code;
const Query = plan.Query;
const Db = table.Db;
const Table = table.Table;
const Allocator = std.mem.Allocator;

/// The result of one statement.
pub const Result = struct {
    err: []const u8 = "", // "" when the statement worked
    is_table: bool = false, // SELECT: names, columns and order are set; else lines
    lines: []const []const u8 = &.{},
    names: std.ArrayList([]const u8) = .empty,
    is_text: std.ArrayList(bool) = .empty,
    ints: std.ArrayList(std.ArrayList(i64)) = .empty, // per output column, used for integer columns
    texts: std.ArrayList(std.ArrayList([]const u8)) = .empty, // per output column, used for text columns
    order: []usize = &.{}, // the rows of the result, after ORDER BY and LIMIT

    pub fn rowCount(r: *const Result) usize {
        return r.order.len;
    }
};

/// What an expression is evaluated on: one combination of rows, and the aggregates of a group.
const Ctx = struct {
    tables: []*const Table,
    rows: []const usize, // combinations, one row number per table, one after the other
    base: ?usize = 0, // where the current combination starts in rows
    aggs: []const i64 = &.{},
    agg_base: usize = 0,

    fn init(a: Allocator, db: *const Db, q: *const Query, rows: []const usize) !Ctx {
        const tables = try a.alloc(*const Table, q.tables.items.len);
        for (q.tables.items, tables) |at, *t| t.* = &db.tables.items[at];
        return .{ .tables = tables, .rows = rows };
    }
};

fn errorResult(a: Allocator, comptime fmt: []const u8, args: anytype) !Result {
    return .{ .err = try std.fmt.allocPrint(a, fmt, args) };
}

fn message(a: Allocator, comptime fmt: []const u8, args: anytype) !Result {
    const lines = try a.alloc([]const u8, 1);
    lines[0] = try std.fmt.allocPrint(a, fmt, args);
    return .{ .lines = lines };
}

// ---- expressions ----

fn flag(b: bool) i64 {
    return @intFromBool(b);
}

fn arith(op: ast.Op, a: i64, b: i64) i64 {
    return switch (op) {
        .add => a + b,
        .sub => a - b,
        .mul => a * b,
        .div => if (b == 0) 0 else @divTrunc(a, b),
        else => if (b == 0) 0 else @rem(a, b),
    };
}

fn testCmp(op: ast.Op, c: std.math.Order) i64 {
    return switch (op) {
        .eq => flag(c == .eq),
        .ne => flag(c != .eq),
        .lt => flag(c == .lt),
        .le => flag(c != .gt),
        .gt => flag(c == .gt),
        else => flag(c != .lt),
    };
}

fn evalInt(c: *const Code, x: *const Ctx) i64 {
    return switch (c.*) {
        .int_lit => |v| v,
        .int_col => |p| if (x.base) |base| x.tables[p.slot].cols.items[p.col].ints.items[x.rows[base + p.slot]] else 0,
        .agg_val => |i| x.aggs[x.agg_base + i],
        .neg => |a| -evalInt(a, x),
        .not => |a| flag(evalInt(a, x) == 0),
        .@"and" => |p| flag(evalInt(p.a, x) != 0 and evalInt(p.b, x) != 0),
        .@"or" => |p| flag(evalInt(p.a, x) != 0 or evalInt(p.b, x) != 0),
        .arith => |p| arith(p.op, evalInt(p.a, x), evalInt(p.b, x)),
        .cmp_int => |p| testCmp(p.op, std.math.order(evalInt(p.a, x), evalInt(p.b, x))),
        .cmp_text => |p| testCmp(p.op, std.mem.order(u8, evalText(p.a, x), evalText(p.b, x))),
        .contains => |p| flag(std.mem.indexOf(u8, evalText(p.a, x), evalText(p.b, x)) != null),
        .starts => |p| flag(std.mem.startsWith(u8, evalText(p.a, x), evalText(p.b, x))),
        else => 0,
    };
}

fn evalText(c: *const Code, x: *const Ctx) []const u8 {
    return switch (c.*) {
        .text_lit => |s| s,
        .text_col => |p| if (x.base) |base| x.tables[p.slot].cols.items[p.col].texts.items[x.rows[base + p.slot]] else "",
        else => "",
    };
}

// ---- rows ----

/// rows of the first table: the rows of the chosen index key, or all live rows
fn candidates(a: Allocator, db: *const Db, q: *const Query) ![]const usize {
    const t = &db.tables.items[q.tables.items[0]];
    if (!q.access.use_index) return table.liveRows(a, t);
    const ix = &t.indexes.items[q.access.index];
    const rows = if (q.access.is_text) ix.rowsOfText(q.access.key_text) else ix.rowsOfInt(q.access.key_int);
    return a.dupe(usize, rows);
}

/// Extends every combination of width w by the matching rows of the joined table.
fn join(a: Allocator, db: *const Db, q: *const Query, rows: []const usize, w: usize, j: plan.JoinPlan) ![]const usize {
    const t = &db.tables.items[q.tables.items[j.slot]];
    // built even when the table has an index, as the Fledge version does
    const built = try table.buildIndex(a, t, j.col);
    const ix = if (j.index) |at| &t.indexes.items[at] else &built;
    const other = &db.tables.items[q.tables.items[j.other_slot]].cols.items[j.other_col];
    var out: std.ArrayList(usize) = .empty;
    const n = rows.len / w;
    for (0..n) |c| {
        const base = c * w;
        const row = rows[base + j.other_slot];
        const matches = if (j.is_text) ix.rowsOfText(other.texts.items[row]) else ix.rowsOfInt(other.ints.items[row]);
        for (matches) |m| {
            try out.appendSlice(a, rows[base .. base + w]);
            try out.append(a, m);
        }
    }
    return out.items;
}

/// Rows of a one-table statement (UPDATE, DELETE) that pass the WHERE.
fn matchingRows(a: Allocator, db: *const Db, q: *const Query) ![]const usize {
    const rows = try candidates(a, db, q);
    if (!q.has_filter) return rows;
    var x: Ctx = try .init(a, db, q, rows);
    var out: std.ArrayList(usize) = .empty;
    for (rows, 0..) |row, i| {
        x.base = i;
        if (evalInt(&q.filter, &x) != 0) try out.append(a, row);
    }
    return out.items;
}

// ---- SELECT ----

fn addColumns(a: Allocator, q: *const Query, r: *Result) !void {
    r.is_table = true;
    for (q.outs.items) |o| {
        try r.names.append(a, o.name);
        try r.is_text.append(a, o.is_text);
        try r.ints.append(a, .empty);
        try r.texts.append(a, .empty);
    }
}

fn emitRow(a: Allocator, q: *const Query, r: *Result, x: *const Ctx) !void {
    for (q.outs.items, 0..) |*o, i| {
        if (o.is_text) {
            try r.texts.items[i].append(a, evalText(&o.code, x));
        } else {
            try r.ints.items[i].append(a, evalInt(&o.code, x));
        }
    }
}

/// the GROUP BY values of the current combination as one text
fn groupKey(a: Allocator, q: *const Query, x: *const Ctx) ![]const u8 {
    var key: std.ArrayList(u8) = .empty;
    for (q.group.items, 0..) |*g, i| {
        if (q.group_text.items[i]) {
            const s = evalText(g, x);
            try key.print(a, "{d}:{s};", .{ s.len, s });
        } else {
            try key.print(a, "{d};", .{evalInt(g, x)});
        }
    }
    return key.items;
}

/// Groups the combinations at bases and emits one output row per group; returns the number of groups.
fn grouped(a: Allocator, q: *const Query, r: *Result, x: *Ctx, bases: []const usize) !usize {
    const na = q.aggs.items.len;
    var firsts: std.ArrayList(?usize) = .empty;
    var ids: std.StringHashMapUnmanaged(usize) = .empty;
    var cnt: std.ArrayList(i64) = .empty;
    var total: std.ArrayList(i64) = .empty;
    var low: std.ArrayList(i64) = .empty;
    var high: std.ArrayList(i64) = .empty;
    const lists = [_]*std.ArrayList(i64){ &cnt, &total, &low, &high };
    if (q.group.items.len == 0) {
        try firsts.append(a, if (bases.len > 0) bases[0] else null);
        for (lists) |l| try l.appendNTimes(a, 0, na);
    }
    for (bases) |b| {
        x.base = b;
        var g: usize = 0;
        if (q.group.items.len != 0) {
            const key = try groupKey(a, q, x);
            const e = try ids.getOrPut(a, key);
            if (e.found_existing) {
                g = e.value_ptr.*;
            } else {
                g = firsts.items.len;
                e.value_ptr.* = g;
                try firsts.append(a, b);
                for (lists) |l| try l.appendNTimes(a, 0, na);
            }
        }
        for (q.aggs.items, 0..) |*spec, ai| {
            const at = g * na + ai;
            cnt.items[at] += 1;
            if (spec.func != .count) {
                const v = evalInt(&spec.arg, x);
                total.items[at] += v;
                if (cnt.items[at] == 1 or v < low.items[at]) low.items[at] = v;
                if (cnt.items[at] == 1 or v > high.items[at]) high.items[at] = v;
            }
        }
    }
    const values = try a.alloc(i64, cnt.items.len);
    for (values, 0..) |*v, at| {
        v.* = switch (q.aggs.items[at % na].func) {
            .count => cnt.items[at],
            .sum => total.items[at],
            .min => low.items[at],
            .max => high.items[at],
            .avg => if (cnt.items[at] > 0) @divTrunc(total.items[at], cnt.items[at]) else 0,
        };
    }
    x.aggs = values;
    for (firsts.items, 0..) |first, g| {
        x.base = first;
        x.agg_base = g * na;
        try emitRow(a, q, r, x);
    }
    return firsts.items.len;
}

const SortContext = struct {
    r: *const Result,
    keys: []const plan.SortKey,

    /// whether output row a comes before row b by the sort keys
    fn lessThan(ctx: SortContext, a: usize, b: usize) bool {
        for (ctx.keys) |k| {
            const c = if (ctx.r.is_text.items[k.col])
                std.mem.order(u8, ctx.r.texts.items[k.col].items[a], ctx.r.texts.items[k.col].items[b])
            else
                std.math.order(ctx.r.ints.items[k.col].items[a], ctx.r.ints.items[k.col].items[b]);
            if (c != .eq) return if (k.desc) c == .gt else c == .lt;
        }
        return false;
    }
};

pub fn runSelect(a: Allocator, db: *const Db, q: *const Query) !Result {
    var r: Result = .{};
    try addColumns(a, q, &r);
    var rows = try candidates(a, db, q);
    var w: usize = 1;
    for (q.joins.items) |j| {
        rows = try join(a, db, q, rows, w, j);
        w += 1;
    }
    var x: Ctx = try .init(a, db, q, rows);
    var bases: std.ArrayList(usize) = .empty;
    for (0..rows.len / w) |c| {
        x.base = c * w;
        if (!q.has_filter or evalInt(&q.filter, &x) != 0) try bases.append(a, c * w);
    }
    var n: usize = undefined;
    if (q.grouped) {
        n = try grouped(a, q, &r, &x, bases.items);
    } else {
        for (bases.items) |b| {
            x.base = b;
            try emitRow(a, q, &r, &x);
        }
        n = bases.items.len;
    }
    const order = try a.alloc(usize, n);
    for (order, 0..) |*o, i| o.* = i;
    if (q.keys.items.len != 0) {
        std.mem.sort(usize, order, SortContext{ .r = &r, .keys = q.keys.items }, SortContext.lessThan); // stable
    }
    r.order = order;
    if (q.has_limit and n > q.limit) r.order = order[0..@intCast(@max(q.limit, 0))];
    return r;
}

// ---- changes ----

fn insert(a: Allocator, db: *Db, ins: ast.Insert, src: []const u8) !Result {
    const at = db.findTable(ins.table) orelse return errorResult(a, "unknown table {s}", .{ins.table});
    const t = &db.tables.items[at];
    const n = t.cols.items.len;
    if (ins.values.len != n) return errorResult(a, "wrong number of values", .{});
    const ints = try a.alloc(i64, n);
    const texts = try a.alloc([]const u8, n);
    @memset(ints, 0);
    @memset(texts, "");
    for (ins.values, 0..) |v, i| {
        const ok = switch (v.e) {
            .num => |k| blk: {
                ints[i] = k;
                break :blk !t.cols.items[i].is_text;
            },
            .str => |s| blk: {
                texts[i] = s;
                break :blk t.cols.items[i].is_text;
            },
            else => false,
        };
        if (!ok) return errorResult(a, "type mismatch in {s}", .{src[v.start..v.end]});
    }
    _ = try table.addRow(db, t, ints, texts);
    return message(a, "(1 rows inserted)", .{});
}

fn update(a: Allocator, db: *Db, q: *const Query) !Result {
    const rows = try matchingRows(a, db, q);
    const ns = q.outs.items.len;
    const ints = try a.alloc(i64, ns);
    const texts = try a.alloc([]const u8, ns);
    const t = &db.tables.items[q.tables.items[0]];
    for (rows) |row| {
        // all new values from the old row first
        const one = [_]usize{row};
        const x: Ctx = try .init(a, db, q, &one);
        for (q.outs.items, 0..) |*o, i| {
            if (o.is_text) texts[i] = evalText(&o.code, &x) else ints[i] = evalInt(&o.code, &x);
        }
        for (q.outs.items, 0..) |o, i| {
            if (o.is_text) {
                try table.setText(db, t, row, q.set_cols.items[i], texts[i]);
            } else {
                try table.setInt(db.gpa, t, row, q.set_cols.items[i], ints[i]);
            }
        }
    }
    return message(a, "({d} rows updated)", .{rows.len});
}

fn delete(a: Allocator, db: *Db, q: *const Query) !Result {
    const rows = try matchingRows(a, db, q);
    const t = &db.tables.items[q.tables.items[0]];
    for (rows) |row| table.deleteRow(db.gpa, t, row);
    return message(a, "({d} rows deleted)", .{rows.len});
}

fn createIndex(a: Allocator, db: *Db, c: ast.CreateIndex) !Result {
    const at = db.findTable(c.table) orelse return errorResult(a, "unknown table {s}", .{c.table});
    const t = &db.tables.items[at];
    const col = table.colIndex(t, c.col) orelse return errorResult(a, "unknown column {s}", .{c.col});
    if (!try table.createIndex(db.gpa, t, col)) return errorResult(a, "duplicate index", .{});
    return message(a, "(index created)", .{});
}

/// Parses, plans and runs one statement; a is the arena of the statement.
pub fn execute(a: Allocator, db: *Db, src: []const u8) !Result {
    const parsed = try parser.parse(a, src);
    if (parsed.err.len != 0) return .{ .err = parsed.err };
    switch (parsed.stmt) {
        .select => |s| {
            const q = try plan.planSelect(a, db, s, src);
            if (q.err.len != 0) return .{ .err = q.err };
            return runSelect(a, db, &q);
        },
        .explain => |s| {
            const q = try plan.planSelect(a, db, s, src);
            if (q.err.len != 0) return .{ .err = q.err };
            return .{ .lines = try plan.explain(a, db, &q) };
        },
        .insert => |i| return insert(a, db, i, src),
        .update => |u| {
            const q = try plan.planUpdate(a, db, u, src);
            if (q.err.len != 0) return .{ .err = q.err };
            return update(a, db, &q);
        },
        .delete => |d| {
            const q = try plan.planDelete(a, db, d, src);
            if (q.err.len != 0) return .{ .err = q.err };
            return delete(a, db, &q);
        },
        .index => |c| return createIndex(a, db, c),
        .none => return .{ .err = "empty statement" },
    }
}
