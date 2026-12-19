//! Recursive descent parser: statement text to syntax tree.
//! After the first error the parser sees only the end token, so every loop stops quickly.
//! Everything is allocated in the arena of the statement.
const std = @import("std");
const ast = @import("ast.zig");
const lexer = @import("lexer.zig");
const Node = ast.Node;
const Token = lexer.Token;
const Allocator = std.mem.Allocator;

pub const Parsed = struct {
    stmt: ast.Stmt,
    err: []const u8, // "" when the statement is valid
};

const Parser = struct {
    a: Allocator,
    src: []const u8,
    toks: []Token,
    pos: usize = 0,
    err: []const u8 = "",

    fn peek(p: *const Parser) Token {
        if (p.err.len != 0) return p.toks[p.toks.len - 1];
        return p.toks[p.pos];
    }

    /// records "unexpected TOKEN at N" for the current token, unless there is an error already
    fn fail(p: *Parser) Allocator.Error!void {
        if (p.err.len == 0) {
            const t = p.toks[p.pos];
            p.err = try std.fmt.allocPrint(p.a, "unexpected {s} at {d}", .{ t.text, t.pos });
        }
    }

    fn advance(p: *Parser) void {
        if (p.err.len == 0 and p.peek().kind != .end) p.pos += 1;
    }

    /// end of the last token taken
    fn lastEnd(p: *const Parser) usize {
        return if (p.pos == 0) 0 else p.toks[p.pos - 1].end;
    }

    fn node(p: *Parser, e: ast.Expr, start: usize, end: usize) Allocator.Error!*const Node {
        const n = try p.a.create(Node);
        n.* = .{ .e = e, .start = start, .end = end };
        return n;
    }

    fn isKw(p: *const Parser, w: []const u8) bool {
        const t = p.peek();
        return t.kind == .keyword and std.mem.eql(u8, t.word, w);
    }

    fn isSym(p: *const Parser, s: []const u8) bool {
        const t = p.peek();
        return t.kind == .sym and std.mem.eql(u8, t.text, s);
    }

    fn acceptKw(p: *Parser, w: []const u8) bool {
        if (p.isKw(w)) {
            p.advance();
            return true;
        }
        return false;
    }

    fn acceptSym(p: *Parser, s: []const u8) bool {
        if (p.isSym(s)) {
            p.advance();
            return true;
        }
        return false;
    }

    fn expectKw(p: *Parser, w: []const u8) Allocator.Error!void {
        if (!p.acceptKw(w)) try p.fail();
    }

    fn expectSym(p: *Parser, s: []const u8) Allocator.Error!void {
        if (!p.acceptSym(s)) try p.fail();
    }

    fn expectIdent(p: *Parser) Allocator.Error![]const u8 {
        const t = p.peek();
        if (t.kind == .ident) {
            p.advance();
            return t.text;
        }
        try p.fail();
        return "";
    }

    fn expectInt(p: *Parser) Allocator.Error!i64 {
        const t = p.peek();
        if (t.kind == .num) {
            p.advance();
            return t.num;
        }
        try p.fail();
        return 0;
    }

    // ---- expressions ----

    /// expr := and {OR and}
    fn expr(p: *Parser) Allocator.Error!*const Node {
        var left = try p.andExpr();
        while (p.acceptKw("OR")) {
            const right = try p.andExpr();
            left = try p.node(.{ .binary = .{ .op = .@"or", .a = left, .b = right } }, left.start, right.end);
        }
        return left;
    }

    /// and := not {AND not}
    fn andExpr(p: *Parser) Allocator.Error!*const Node {
        var left = try p.notExpr();
        while (p.acceptKw("AND")) {
            const right = try p.notExpr();
            left = try p.node(.{ .binary = .{ .op = .@"and", .a = left, .b = right } }, left.start, right.end);
        }
        return left;
    }

    /// not := NOT not | cmp
    fn notExpr(p: *Parser) Allocator.Error!*const Node {
        const start = p.peek().pos;
        if (p.acceptKw("NOT")) {
            const inner = try p.notExpr();
            return p.node(.{ .unary = .{ .op = .not, .a = inner } }, start, inner.end);
        }
        return p.cmp();
    }

    /// the comparison operator at the current token, or null
    fn cmpOp(p: *const Parser) ?ast.Op {
        const t = p.peek();
        if (t.kind == .keyword) {
            if (std.mem.eql(u8, t.word, "CONTAINS")) return .contains;
            if (std.mem.eql(u8, t.word, "STARTS")) return .starts;
            return null;
        }
        if (t.kind != .sym) return null;
        const ops = .{ .{ "=", .eq }, .{ "!=", .ne }, .{ "<", .lt }, .{ "<=", .le }, .{ ">", .gt }, .{ ">=", .ge } };
        inline for (ops) |o| {
            if (std.mem.eql(u8, t.text, o[0])) return o[1];
        }
        return null;
    }

    /// cmp := sum [op sum]
    fn cmp(p: *Parser) Allocator.Error!*const Node {
        const left = try p.sum();
        const op = p.cmpOp() orelse return left;
        p.advance();
        const right = try p.sum();
        return p.node(.{ .binary = .{ .op = op, .a = left, .b = right } }, left.start, right.end);
    }

    /// sum := prod {(+|-) prod}
    fn sum(p: *Parser) Allocator.Error!*const Node {
        var left = try p.prod();
        while (true) {
            const op: ast.Op = if (p.isSym("+")) .add else if (p.isSym("-")) .sub else break;
            p.advance();
            const right = try p.prod();
            left = try p.node(.{ .binary = .{ .op = op, .a = left, .b = right } }, left.start, right.end);
        }
        return left;
    }

    /// prod := unary {(*|/|%) unary}
    fn prod(p: *Parser) Allocator.Error!*const Node {
        var left = try p.unary();
        while (true) {
            const op: ast.Op = if (p.isSym("*")) .mul else if (p.isSym("/")) .div else if (p.isSym("%")) .mod else break;
            p.advance();
            const right = try p.unary();
            left = try p.node(.{ .binary = .{ .op = op, .a = left, .b = right } }, left.start, right.end);
        }
        return left;
    }

    /// unary := - unary | atom
    fn unary(p: *Parser) Allocator.Error!*const Node {
        const start = p.peek().pos;
        if (p.acceptSym("-")) {
            const inner = try p.unary();
            return p.node(.{ .unary = .{ .op = .neg, .a = inner } }, start, inner.end);
        }
        return p.atom();
    }

    /// colref := ident [. ident]
    fn colref(p: *Parser) Allocator.Error!*const Node {
        const start = p.peek().pos;
        const first = try p.expectIdent();
        if (p.acceptSym(".")) {
            const second = try p.expectIdent();
            return p.node(.{ .col = .{ .table = first, .col = second } }, start, p.lastEnd());
        }
        return p.node(.{ .col = .{ .table = "", .col = first } }, start, p.lastEnd());
    }

    /// atom := int | 'text' | colref | agg ( expr ) | COUNT ( * ) | ( expr )
    fn atom(p: *Parser) Allocator.Error!*const Node {
        const t = p.peek();
        switch (t.kind) {
            .num => {
                p.advance();
                return p.node(.{ .num = t.num }, t.pos, t.end);
            },
            .str => {
                p.advance();
                return p.node(.{ .str = t.word }, t.pos, t.end);
            },
            .ident => return p.colref(),
            .keyword => if (aggFunc(t.word)) |f| {
                p.advance();
                try p.expectSym("(");
                if (f == .count and p.acceptSym("*")) {
                    try p.expectSym(")");
                    return p.node(.count_star, t.pos, p.lastEnd());
                }
                const arg = try p.expr();
                try p.expectSym(")");
                return p.node(.{ .agg = .{ .func = f, .a = arg } }, t.pos, p.lastEnd());
            },
            else => {},
        }
        if (p.acceptSym("(")) {
            const inner = try p.expr();
            try p.expectSym(")");
            return p.node(inner.e, t.pos, p.lastEnd());
        }
        try p.fail();
        return &ast.empty_node;
    }

    // ---- statements ----

    fn item(p: *Parser) Allocator.Error!ast.Item {
        const start = p.peek().pos;
        const e = try p.expr();
        const text = p.src[start..@max(start, p.lastEnd())];
        var alias: []const u8 = "";
        if (p.acceptKw("AS")) alias = try p.expectIdent();
        return .{ .expr = e, .alias = alias, .text = text };
    }

    /// oitem := (ident | ident.ident | int) [ASC | DESC]
    fn orderItem(p: *Parser) Allocator.Error!ast.OrderItem {
        var o: ast.OrderItem = .{};
        if (p.peek().kind == .num) {
            o.position = try p.expectInt();
        } else {
            o.name = try p.expectIdent();
            if (p.acceptSym(".")) {
                o.name = try std.mem.concat(p.a, u8, &.{ o.name, ".", try p.expectIdent() });
            }
        }
        if (p.acceptKw("DESC")) {
            o.desc = true;
        } else {
            _ = p.acceptKw("ASC");
        }
        return o;
    }

    fn select(p: *Parser) Allocator.Error!ast.Select {
        var s: ast.Select = .{};
        try p.expectKw("SELECT");
        if (p.acceptSym("*")) {
            s.star = true;
        } else {
            var items: std.ArrayList(ast.Item) = .empty;
            try items.append(p.a, try p.item());
            while (p.acceptSym(",")) try items.append(p.a, try p.item());
            s.items = items.items;
        }
        try p.expectKw("FROM");
        s.table = try p.expectIdent();
        var joins: std.ArrayList(ast.Join) = .empty;
        while (p.acceptKw("JOIN")) {
            const name = try p.expectIdent();
            try p.expectKw("ON");
            const left = try p.colref();
            try p.expectSym("=");
            const right = try p.colref();
            const cond = try p.node(.{ .binary = .{ .op = .eq, .a = left, .b = right } }, left.start, right.end);
            try joins.append(p.a, .{ .table = name, .cond = cond });
        }
        s.joins = joins.items;
        if (p.acceptKw("WHERE")) {
            s.has_where = true;
            s.cond = try p.expr();
        }
        if (p.acceptKw("GROUP")) {
            try p.expectKw("BY");
            var group: std.ArrayList(*const Node) = .empty;
            try group.append(p.a, try p.colref());
            while (p.acceptSym(",")) try group.append(p.a, try p.colref());
            s.group = group.items;
        }
        if (p.acceptKw("ORDER")) {
            try p.expectKw("BY");
            var order: std.ArrayList(ast.OrderItem) = .empty;
            try order.append(p.a, try p.orderItem());
            while (p.acceptSym(",")) try order.append(p.a, try p.orderItem());
            s.order = order.items;
        }
        if (p.acceptKw("LIMIT")) {
            s.has_limit = true;
            s.limit = try p.expectInt();
        }
        return s;
    }

    /// literal := int | -int | 'text'
    fn literal(p: *Parser) Allocator.Error!*const Node {
        const t = p.peek();
        if (t.kind == .str) {
            p.advance();
            return p.node(.{ .str = t.word }, t.pos, t.end);
        }
        const neg = p.acceptSym("-");
        const v = try p.expectInt();
        return p.node(.{ .num = if (neg) -v else v }, t.pos, p.lastEnd());
    }

    fn insert(p: *Parser) Allocator.Error!ast.Insert {
        try p.expectKw("INSERT");
        try p.expectKw("INTO");
        const name = try p.expectIdent();
        try p.expectKw("VALUES");
        try p.expectSym("(");
        var values: std.ArrayList(*const Node) = .empty;
        try values.append(p.a, try p.literal());
        while (p.acceptSym(",")) try values.append(p.a, try p.literal());
        try p.expectSym(")");
        return .{ .table = name, .values = values.items };
    }

    fn assign(p: *Parser) Allocator.Error!ast.Assign {
        const col = try p.expectIdent();
        try p.expectSym("=");
        return .{ .col = col, .expr = try p.expr() };
    }

    fn update(p: *Parser) Allocator.Error!ast.Update {
        try p.expectKw("UPDATE");
        const name = try p.expectIdent();
        try p.expectKw("SET");
        var sets: std.ArrayList(ast.Assign) = .empty;
        try sets.append(p.a, try p.assign());
        while (p.acceptSym(",")) try sets.append(p.a, try p.assign());
        var u: ast.Update = .{ .table = name, .sets = sets.items };
        if (p.acceptKw("WHERE")) {
            u.has_where = true;
            u.cond = try p.expr();
        }
        return u;
    }

    fn delete(p: *Parser) Allocator.Error!ast.Delete {
        try p.expectKw("DELETE");
        try p.expectKw("FROM");
        var d: ast.Delete = .{ .table = try p.expectIdent() };
        if (p.acceptKw("WHERE")) {
            d.has_where = true;
            d.cond = try p.expr();
        }
        return d;
    }

    fn createIndex(p: *Parser) Allocator.Error!ast.CreateIndex {
        try p.expectKw("CREATE");
        try p.expectKw("INDEX");
        try p.expectKw("ON");
        const name = try p.expectIdent();
        try p.expectSym("(");
        const col = try p.expectIdent();
        try p.expectSym(")");
        return .{ .table = name, .col = col };
    }
};

fn aggFunc(w: []const u8) ?ast.AggFunc {
    const names = .{ .{ "COUNT", .count }, .{ "SUM", .sum }, .{ "MIN", .min }, .{ "MAX", .max }, .{ "AVG", .avg } };
    inline for (names) |n| {
        if (std.mem.eql(u8, w, n[0])) return n[1];
    }
    return null;
}

/// Parses one statement. An optional ";" may end it; nothing may follow.
pub fn parse(a: Allocator, src: []const u8) Allocator.Error!Parsed {
    var p: Parser = .{ .a = a, .src = src, .toks = try lexer.tokenize(a, src) };
    var stmt: ast.Stmt = .none;
    if (p.isKw("SELECT")) {
        stmt = .{ .select = try p.select() };
    } else if (p.acceptKw("EXPLAIN")) {
        stmt = .{ .explain = try p.select() };
    } else if (p.isKw("INSERT")) {
        stmt = .{ .insert = try p.insert() };
    } else if (p.isKw("UPDATE")) {
        stmt = .{ .update = try p.update() };
    } else if (p.isKw("DELETE")) {
        stmt = .{ .delete = try p.delete() };
    } else if (p.isKw("CREATE")) {
        stmt = .{ .index = try p.createIndex() };
    } else {
        try p.fail();
    }
    _ = p.acceptSym(";");
    if (p.peek().kind != .end) try p.fail();
    return .{ .stmt = stmt, .err = p.err };
}
