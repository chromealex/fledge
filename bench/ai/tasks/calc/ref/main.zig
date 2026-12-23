const std = @import("std");

const Tok = union(enum) { num: i64, op: u8 };
const Bad = error{Bad};

const Parser = struct {
    ts: []const Tok,
    pos: usize = 0,

    fn peek(p: *Parser) u8 {
        if (p.pos >= p.ts.len) return 0;
        return switch (p.ts[p.pos]) {
            .num => 'n',
            .op => |c| c,
        };
    }
    fn expr(p: *Parser) Bad!i64 {
        var v = try p.term();
        while (p.peek() == '+' or p.peek() == '-') {
            const op = p.peek();
            p.pos += 1;
            const w = try p.term();
            v = if (op == '+') v + w else v - w;
        }
        return v;
    }
    fn term(p: *Parser) Bad!i64 {
        var v = try p.unary();
        while (p.peek() == '*' or p.peek() == '/') {
            const op = p.peek();
            p.pos += 1;
            const w = try p.unary();
            if (op == '*') {
                v *= w;
            } else if (w == 0) {
                return error.Bad;
            } else {
                v = @divTrunc(v, w);
            }
        }
        return v;
    }
    fn unary(p: *Parser) Bad!i64 {
        switch (p.peek()) {
            '-' => {
                p.pos += 1;
                return -(try p.unary());
            },
            '(' => {
                p.pos += 1;
                const v = try p.expr();
                if (p.peek() != ')') return error.Bad;
                p.pos += 1;
                return v;
            },
            'n' => {
                p.pos += 1;
                return p.ts[p.pos - 1].num;
            },
            else => return error.Bad,
        }
    }
};

fn eval(a: std.mem.Allocator, line: []const u8) !i64 {
    var ts: std.ArrayList(Tok) = .empty;
    var i: usize = 0;
    while (i < line.len) {
        const c = line[i];
        if (c == ' ' or c == '\t') {
            i += 1;
        } else if (std.ascii.isDigit(c)) {
            const s = i;
            while (i < line.len and std.ascii.isDigit(line[i])) i += 1;
            if (i - s > 12) return error.Bad;
            try ts.append(a, .{ .num = try std.fmt.parseInt(i64, line[s..i], 10) });
        } else if (std.mem.indexOfScalar(u8, "+-*/()", c) != null) {
            try ts.append(a, .{ .op = c });
            i += 1;
        } else return error.Bad;
    }
    var p: Parser = .{ .ts = ts.items };
    const v = try p.expr();
    if (p.pos != ts.items.len) return error.Bad;
    return v;
}

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        if (std.mem.trim(u8, line, " \t").len == 0) continue;
        if (eval(a, line)) |v| {
            try w.interface.print("{d}\n", .{v});
        } else |_| {
            try w.interface.print("error\n", .{});
        }
    }
    try w.interface.flush();
}
