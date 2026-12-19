//! Binds names of a statement to tables and columns, checks types and picks the access path.
//! Everything is allocated in the arena of the statement.
const std = @import("std");
const ast = @import("ast.zig");
const table = @import("table.zig");
const Node = ast.Node;
const Db = table.Db;
const Table = table.Table;
const Allocator = std.mem.Allocator;

const Pair = struct { a: *const Code, b: *const Code };
const OpPair = struct { op: ast.Op, a: *const Code, b: *const Code };
const Cell = struct { slot: usize, col: usize }; // slot of the table in the query, column

/// An expression with columns resolved and types checked.
pub const Code = union(enum) {
    int_lit: i64,
    text_lit: []const u8,
    int_col: Cell,
    text_col: Cell,
    agg_val: usize, // value of the aggregate with this number in the current group
    neg: *const Code,
    not: *const Code,
    @"and": Pair,
    @"or": Pair,
    arith: OpPair, // add .. mod
    cmp_int: OpPair, // eq .. ge
    cmp_text: OpPair,
    contains: Pair,
    starts: Pair,
};

const Bound = struct {
    code: Code,
    is_text: bool,
};

const bad: Bound = .{ .code = .{ .int_lit = 0 }, .is_text = false };

pub const AggSpec = struct {
    func: ast.AggFunc,
    arg: Code, // not used by COUNT
};

/// where the rows of the first table come from
pub const Access = struct {
    use_index: bool = false,
    index: usize = 0, // position in the table's indexes
    col: usize = 0,
    is_text: bool = false,
    key_int: i64 = 0,
    key_text: []const u8 = "",
};

pub const JoinPlan = struct {
    slot: usize, // slot of the joined table
    col: usize, // its ON column
    other_slot: usize, // the earlier table of the ON condition
    other_col: usize,
    is_text: bool,
    index: ?usize, // index of the joined table on col, or null for a temporary hash table
};

pub const OutCol = struct {
    name: []const u8,
    code: Code,
    is_text: bool,
};

pub const SortKey = struct {
    col: usize, // output column
    desc: bool,
};

pub const Query = struct {
    err: []const u8 = "",
    tables: std.ArrayList(usize) = .empty, // positions in the database: FROM table, then the joined ones (the slots)
    names: std.ArrayList([]const u8) = .empty,
    access: Access = .{},
    joins: std.ArrayList(JoinPlan) = .empty,
    has_filter: bool = false,
    filter: Code = .{ .int_lit = 1 },
    group: std.ArrayList(Code) = .empty,
    group_text: std.ArrayList(bool) = .empty,
    grouped: bool = false, // GROUP BY or aggregates: output rows are groups
    aggs: std.ArrayList(AggSpec) = .empty,
    outs: std.ArrayList(OutCol) = .empty, // output columns; for UPDATE the new values
    set_cols: std.ArrayList(usize) = .empty, // UPDATE: the column each of outs goes to
    keys: std.ArrayList(SortKey) = .empty,
    has_limit: bool = false,
    limit: i64 = 0,
};

const ColPos = struct {
    slot: usize,
    col: usize,
    is_text: bool,

    fn code(p: ColPos) Code {
        const c: Cell = .{ .slot = p.slot, .col = p.col };
        return if (p.is_text) .{ .text_col = c } else .{ .int_col = c };
    }
};

const Binder = struct {
    a: Allocator,
    src: []const u8,
    db: *const Db,
    q: *const Query, // its tables and names
    visible: usize, // only the first slots can be named (ON conditions)
    aggs_ok: bool = false,
    in_agg: bool = false,
    aggs: std.ArrayList(AggSpec) = .empty,
    err: []const u8 = "",

    fn init(a: Allocator, src: []const u8, db: *const Db, q: *const Query) Binder {
        return .{ .a = a, .src = src, .db = db, .q = q, .visible = q.tables.items.len };
    }

    fn tableAt(b: *const Binder, slot: usize) *const Table {
        return &b.db.tables.items[b.q.tables.items[slot]];
    }

    fn fail(b: *Binder, comptime fmt: []const u8, args: anytype) !void {
        if (b.err.len == 0) b.err = try std.fmt.allocPrint(b.a, fmt, args);
    }

    fn textOf(b: *const Binder, n: *const Node) []const u8 {
        return b.src[n.start..n.end];
    }

    fn mismatch(b: *Binder, n: *const Node) !void {
        try b.fail("type mismatch in {s}", .{b.textOf(n)});
    }

    fn box(b: *Binder, c: Code) !*const Code {
        const p = try b.a.create(Code);
        p.* = c;
        return p;
    }

    /// Finds a column: table.col, or col alone if exactly one visible table has it.
    fn resolve(b: *Binder, qual: []const u8, col: []const u8) !?ColPos {
        if (qual.len != 0) {
            for (0..b.visible) |s| {
                if (std.mem.eql(u8, b.q.names.items[s], qual)) {
                    const t = b.tableAt(s);
                    const ci = table.colIndex(t, col) orelse break;
                    return .{ .slot = s, .col = ci, .is_text = t.cols.items[ci].is_text };
                }
            }
            try b.fail("unknown column {s}.{s}", .{ qual, col });
            return null;
        }
        var found: ?ColPos = null;
        var count: usize = 0;
        for (0..b.visible) |s| {
            if (table.colIndex(b.tableAt(s), col)) |ci| {
                count += 1;
                if (found == null) found = .{ .slot = s, .col = ci, .is_text = b.tableAt(s).cols.items[ci].is_text };
            }
        }
        if (count == 0) {
            try b.fail("unknown column {s}", .{col});
            return null;
        }
        if (count > 1) {
            try b.fail("ambiguous column {s}", .{col});
            return null;
        }
        return found;
    }

    fn aggregate(b: *Binder, n: *const Node, func: ast.AggFunc, arg: ?*const Node) Allocator.Error!Bound {
        if (!b.aggs_ok or b.in_agg) {
            try b.fail("aggregate not allowed here", .{});
            return bad;
        }
        var code: Code = .{ .int_lit = 0 };
        if (arg) |x_node| {
            b.in_agg = true;
            const x = try b.bind(x_node);
            b.in_agg = false;
            if (b.err.len != 0) return bad;
            if (x.is_text and func != .count) {
                try b.mismatch(n);
                return bad;
            }
            code = x.code;
        }
        try b.aggs.append(b.a, .{ .func = func, .arg = code });
        return .{ .code = .{ .agg_val = b.aggs.items.len - 1 }, .is_text = false };
    }

    fn binary(b: *Binder, n: *const Node, op: ast.Op, l: Bound, r: Bound) !Bound {
        const pair: Pair = .{ .a = try b.box(l.code), .b = try b.box(r.code) };
        const op_pair: OpPair = .{ .op = op, .a = pair.a, .b = pair.b };
        switch (op) {
            .contains, .starts => {
                if (!l.is_text or !r.is_text) {
                    try b.mismatch(n);
                    return bad;
                }
                const code: Code = if (op == .contains) .{ .contains = pair } else .{ .starts = pair };
                return .{ .code = code, .is_text = false };
            },
            .eq, .ne, .lt, .le, .gt, .ge => {
                if (l.is_text != r.is_text) {
                    try b.mismatch(n);
                    return bad;
                }
                const code: Code = if (l.is_text) .{ .cmp_text = op_pair } else .{ .cmp_int = op_pair };
                return .{ .code = code, .is_text = false };
            },
            else => {},
        }
        // arithmetic, AND, OR: integers only
        if (l.is_text or r.is_text) {
            try b.mismatch(n);
            return bad;
        }
        const code: Code = switch (op) {
            .@"and" => .{ .@"and" = pair },
            .@"or" => .{ .@"or" = pair },
            else => .{ .arith = op_pair },
        };
        return .{ .code = code, .is_text = false };
    }

    /// Binds an expression; on an error b.err is set and the result is a placeholder.
    fn bind(b: *Binder, n: *const Node) Allocator.Error!Bound {
        if (b.err.len != 0) return bad;
        switch (n.e) {
            .num => |v| return .{ .code = .{ .int_lit = v }, .is_text = false },
            .str => |s| return .{ .code = .{ .text_lit = s }, .is_text = true },
            .col => |c| {
                const p = try b.resolve(c.table, c.col) orelse return bad;
                return .{ .code = p.code(), .is_text = p.is_text };
            },
            .unary => |u| {
                const x = try b.bind(u.a);
                if (b.err.len != 0) return bad;
                if (x.is_text) {
                    try b.mismatch(n);
                    return bad;
                }
                const inner = try b.box(x.code);
                const code: Code = if (u.op == .neg) .{ .neg = inner } else .{ .not = inner };
                return .{ .code = code, .is_text = false };
            },
            .binary => |e| {
                const l = try b.bind(e.a);
                const r = try b.bind(e.b);
                if (b.err.len != 0) return bad;
                return b.binary(n, e.op, l, r);
            },
            .agg => |g| return b.aggregate(n, g.func, g.a),
            .count_star => return b.aggregate(n, .count, null),
        }
    }

    /// Binds a WHERE condition, which must be an integer.
    fn bindCond(b: *Binder, n: *const Node) !Code {
        b.aggs_ok = false;
        const x = try b.bind(n);
        if (b.err.len == 0 and x.is_text) try b.mismatch(n);
        return x.code;
    }
};

fn addTable(a: Allocator, q: *Query, db: *const Db, name: []const u8) !bool {
    const at = db.findTable(name) orelse {
        q.err = try std.fmt.allocPrint(a, "unknown table {s}", .{name});
        return false;
    };
    try q.tables.append(a, at);
    try q.names.append(a, name);
    return true;
}

// ---- access path ----

/// the conjuncts of a chain of AND, in source order
fn conjuncts(a: Allocator, n: *const Node, out: *std.ArrayList(*const Node)) !void {
    switch (n.e) {
        .binary => |e| if (e.op == .@"and") {
            try conjuncts(a, e.a, out);
            try conjuncts(a, e.b, out);
            return;
        },
        else => {},
    }
    try out.append(a, n);
}

/// Uses an index for "col = literal" when col is an indexed column of the first table.
fn tryIndex(b: *Binder, q: *Query, col: *const Node, lit: *const Node) !bool {
    const c = switch (col.e) {
        .col => |c| c,
        else => return false,
    };
    var key_int: i64 = 0;
    var key_text: []const u8 = "";
    switch (lit.e) {
        .num => |v| key_int = v,
        .str => |s| key_text = s,
        else => return false,
    }
    const p = try b.resolve(c.table, c.col) orelse return false;
    if (p.slot != 0) return false;
    const at = table.findIndex(b.tableAt(0), p.col) orelse return false;
    q.access = .{ .use_index = true, .index = at, .col = p.col, .is_text = p.is_text, .key_int = key_int, .key_text = key_text };
    return true;
}

fn chooseAccess(b: *Binder, q: *Query, has_where: bool, cond: *const Node) !void {
    if (!has_where) return;
    var parts: std.ArrayList(*const Node) = .empty;
    try conjuncts(b.a, cond, &parts);
    for (parts.items) |n| {
        switch (n.e) {
            .binary => |e| if (e.op == .eq and (try tryIndex(b, q, e.a, e.b) or try tryIndex(b, q, e.b, e.a))) return,
            else => {},
        }
    }
}

// ---- statements ----

fn planJoin(b: *Binder, q: *Query, k: usize, j: ast.Join) !void {
    const slot = k + 1;
    b.visible = slot + 1;
    b.aggs_ok = false;
    var lq: []const u8 = "";
    var lc: []const u8 = "";
    var rq: []const u8 = "";
    var rc: []const u8 = "";
    var right_text: []const u8 = "";
    switch (j.cond.e) {
        .binary => |e| {
            switch (e.a.e) {
                .col => |c| {
                    lq = c.table;
                    lc = c.col;
                },
                else => {},
            }
            switch (e.b.e) {
                .col => |c| {
                    rq = c.table;
                    rc = c.col;
                },
                else => {},
            }
            right_text = b.textOf(e.b);
        },
        else => {},
    }
    const lp = try b.resolve(lq, lc) orelse return;
    const rp = try b.resolve(rq, rc) orelse return;
    var mine = lp;
    var other = rp;
    if (rp.slot == slot and lp.slot < slot) {
        mine = rp;
        other = lp;
    } else if (!(lp.slot == slot and rp.slot < slot)) {
        try b.fail("unknown column {s}", .{right_text});
        return;
    }
    if (mine.is_text != other.is_text) {
        try b.mismatch(j.cond);
        return;
    }
    try q.joins.append(b.a, .{ .slot = slot, .col = mine.col, .other_slot = other.slot, .other_col = other.col, .is_text = mine.is_text, .index = table.findIndex(b.tableAt(slot), mine.col) });
}

fn planOrder(a: Allocator, q: *Query, s: ast.Select) !void {
    for (s.order) |o| {
        var col: ?usize = null;
        if (o.name.len == 0) {
            if (o.position >= 1 and o.position <= q.outs.items.len) col = @intCast(o.position - 1);
        } else {
            for (q.outs.items, 0..) |out, i| {
                if (std.mem.eql(u8, out.name, o.name)) {
                    col = i;
                    break;
                }
            }
        }
        const c = col orelse {
            q.err = if (o.name.len == 0)
                try std.fmt.allocPrint(a, "unknown column {d}", .{o.position})
            else
                try std.fmt.allocPrint(a, "unknown column {s}", .{o.name});
            return;
        };
        try q.keys.append(a, .{ .col = c, .desc = o.desc });
    }
}

/// Plans a SELECT. Errors are found in the order: tables, items, ON, WHERE, GROUP BY, ORDER BY.
pub fn planSelect(a: Allocator, db: *const Db, s: ast.Select, src: []const u8) !Query {
    var q: Query = .{};
    if (!try addTable(a, &q, db, s.table)) return q;
    for (s.joins) |j| {
        if (!try addTable(a, &q, db, j.table)) return q;
    }
    var b: Binder = .init(a, src, db, &q);
    if (s.star) {
        for (q.tables.items, 0..) |at, slot| {
            const t = &db.tables.items[at];
            for (t.cols.items, 0..) |c, ci| {
                const p: ColPos = .{ .slot = slot, .col = ci, .is_text = c.is_text };
                const name = try std.fmt.allocPrint(a, "{s}.{s}", .{ t.name, c.name });
                try q.outs.append(a, .{ .name = name, .code = p.code(), .is_text = p.is_text });
            }
        }
    } else {
        for (s.items) |it| {
            b.aggs_ok = true;
            const x = try b.bind(it.expr);
            const name = if (it.alias.len == 0) it.text else it.alias;
            try q.outs.append(a, .{ .name = name, .code = x.code, .is_text = x.is_text });
        }
    }
    for (s.joins, 0..) |j, k| {
        if (b.err.len == 0) try planJoin(&b, &q, k, j);
    }
    b.visible = q.tables.items.len;
    if (s.has_where) {
        q.has_filter = true;
        q.filter = try b.bindCond(s.cond);
    }
    for (s.group) |g| {
        b.aggs_ok = false;
        const x = try b.bind(g);
        try q.group.append(a, x.code);
        try q.group_text.append(a, x.is_text);
    }
    if (b.err.len != 0) {
        q.err = b.err;
        return q;
    }
    q.aggs = b.aggs;
    q.grouped = q.group.items.len != 0 or q.aggs.items.len != 0;
    try planOrder(a, &q, s);
    if (q.err.len != 0) return q;
    q.has_limit = s.has_limit;
    q.limit = s.limit;
    try chooseAccess(&b, &q, s.has_where, s.cond);
    return q;
}

/// Plans UPDATE: outs[i] is the new value of column set_cols[i].
pub fn planUpdate(a: Allocator, db: *const Db, u: ast.Update, src: []const u8) !Query {
    var q: Query = .{};
    if (!try addTable(a, &q, db, u.table)) return q;
    var b: Binder = .init(a, src, db, &q);
    const t = &db.tables.items[q.tables.items[0]];
    for (u.sets) |set| {
        const ci = table.colIndex(t, set.col) orelse {
            try b.fail("unknown column {s}", .{set.col});
            break;
        };
        b.aggs_ok = false;
        const x = try b.bind(set.expr);
        if (b.err.len == 0 and x.is_text != t.cols.items[ci].is_text) try b.mismatch(set.expr);
        try q.outs.append(a, .{ .name = set.col, .code = x.code, .is_text = x.is_text });
        try q.set_cols.append(a, ci);
    }
    if (u.has_where) {
        q.has_filter = true;
        q.filter = try b.bindCond(u.cond);
    }
    if (b.err.len != 0) {
        q.err = b.err;
        return q;
    }
    try chooseAccess(&b, &q, u.has_where, u.cond);
    return q;
}

pub fn planDelete(a: Allocator, db: *const Db, d: ast.Delete, src: []const u8) !Query {
    var q: Query = .{};
    if (!try addTable(a, &q, db, d.table)) return q;
    var b: Binder = .init(a, src, db, &q);
    if (d.has_where) {
        q.has_filter = true;
        q.filter = try b.bindCond(d.cond);
    }
    if (b.err.len != 0) {
        q.err = b.err;
        return q;
    }
    try chooseAccess(&b, &q, d.has_where, d.cond);
    return q;
}

/// The lines EXPLAIN prints.
pub fn explain(a: Allocator, db: *const Db, q: *const Query) ![]const []const u8 {
    var lines: std.ArrayList([]const u8) = .empty;
    const t = &db.tables.items[q.tables.items[0]];
    if (q.access.use_index) {
        const col = t.cols.items[q.access.col].name;
        try lines.append(a, if (q.access.is_text)
            try std.fmt.allocPrint(a, "index {s}.{s} = '{s}'", .{ t.name, col, q.access.key_text })
        else
            try std.fmt.allocPrint(a, "index {s}.{s} = {d}", .{ t.name, col, q.access.key_int }));
    } else {
        try lines.append(a, try std.fmt.allocPrint(a, "scan {s}", .{t.name}));
    }
    for (q.joins.items) |j| {
        const jt = &db.tables.items[q.tables.items[j.slot]];
        const how = if (j.index != null) "index" else "hash";
        try lines.append(a, try std.fmt.allocPrint(a, "join {s} by {s} {s}.{s}", .{ jt.name, how, jt.name, jt.cols.items[j.col].name }));
    }
    if (q.has_filter) try lines.append(a, "filter");
    if (q.group.items.len != 0) {
        try lines.append(a, try std.fmt.allocPrint(a, "group by {d} columns", .{q.group.items.len}));
    } else if (q.aggs.items.len != 0) {
        try lines.append(a, "aggregate");
    }
    if (q.keys.items.len != 0) try lines.append(a, try std.fmt.allocPrint(a, "sort by {d} keys", .{q.keys.items.len}));
    if (q.has_limit) try lines.append(a, try std.fmt.allocPrint(a, "limit {d}", .{q.limit}));
    return lines.items;
}
