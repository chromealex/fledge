//! Syntax tree of the statements.

/// operators of unary and binary nodes
pub const Op = enum { add, sub, mul, div, mod, eq, ne, lt, le, gt, ge, @"and", @"or", contains, starts, neg, not };

/// aggregate functions
pub const AggFunc = enum { count, sum, min, max, avg };

pub const Expr = union(enum) {
    num: i64,
    str: []const u8,
    col: struct { table: []const u8, col: []const u8 }, // table "" when not given
    unary: struct { op: Op, a: *const Node },
    binary: struct { op: Op, a: *const Node, b: *const Node },
    agg: struct { func: AggFunc, a: *const Node },
    count_star,
};

/// An expression with the byte range of its source text.
pub const Node = struct {
    e: Expr,
    start: usize,
    end: usize,
};

/// a placeholder for missing parts
pub const empty_node: Node = .{ .e = .{ .num = 0 }, .start = 0, .end = 0 };

pub const Item = struct {
    expr: *const Node,
    alias: []const u8, // "" when there is none
    text: []const u8, // source text of the item, without the alias
};

pub const Join = struct {
    table: []const u8,
    cond: *const Node, // binary(eq, col, col)
};

pub const OrderItem = struct {
    name: []const u8 = "", // output column name, or "" when given by position
    position: i64 = 0,
    desc: bool = false,
};

pub const Select = struct {
    star: bool = false,
    items: []Item = &.{},
    table: []const u8 = "",
    joins: []Join = &.{},
    has_where: bool = false,
    cond: *const Node = &empty_node,
    group: []*const Node = &.{}, // col nodes
    order: []OrderItem = &.{},
    has_limit: bool = false,
    limit: i64 = 0,
};

pub const Assign = struct {
    col: []const u8,
    expr: *const Node,
};

pub const Insert = struct {
    table: []const u8,
    values: []*const Node, // num or str
};

pub const Update = struct {
    table: []const u8,
    sets: []Assign,
    has_where: bool = false,
    cond: *const Node = &empty_node,
};

pub const Delete = struct {
    table: []const u8,
    has_where: bool = false,
    cond: *const Node = &empty_node,
};

pub const CreateIndex = struct {
    table: []const u8,
    col: []const u8,
};

pub const Stmt = union(enum) {
    select: Select,
    explain: Select,
    insert: Insert,
    update: Update,
    delete: Delete,
    index: CreateIndex,
    none,
};
