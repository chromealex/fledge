const std = @import("std");

const Change = struct { item: []const u8, n: i64 };

fn lessThan(_: void, a: []const u8, b: []const u8) bool {
    return std.mem.lessThan(u8, a, b);
}

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    const out = &w.interface;
    var stock: std.StringHashMap(i64) = .init(a);
    var done: std.ArrayList(Change) = .empty;
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        var parts = std.mem.tokenizeAny(u8, line, " \t\r");
        const cmd = parts.next() orelse continue;
        if (std.mem.eql(u8, cmd, "report")) {
            var items: usize = 0;
            var units: i64 = 0;
            var vi = stock.valueIterator();
            while (vi.next()) |v| {
                if (v.* > 0) {
                    items += 1;
                    units += v.*;
                }
            }
            try out.print("report: {d} items, {d} units\n", .{ items, units });
            continue;
        }
        if (std.mem.eql(u8, cmd, "undo")) {
            if (done.pop()) |c| {
                stock.getPtr(c.item).?.* -= c.n;
            } else {
                try out.print("error: nothing to undo\n", .{});
            }
            continue;
        }
        const item = parts.next().?;
        const n = try std.fmt.parseInt(i64, parts.next().?, 10);
        const have = stock.get(item) orelse 0;
        if (std.mem.eql(u8, cmd, "add")) {
            try stock.put(item, have + n);
            try done.append(a, .{ .item = item, .n = n });
        } else if (std.mem.eql(u8, cmd, "remove")) {
            if (have < n) {
                try out.print("error: not enough {s}\n", .{item});
            } else {
                try stock.put(item, have - n);
                try done.append(a, .{ .item = item, .n = -n });
            }
        }
    }
    var names: std.ArrayList([]const u8) = .empty;
    var it = stock.keyIterator();
    while (it.next()) |k| try names.append(a, k.*);
    std.mem.sort([]const u8, names.items, {}, lessThan);
    for (names.items) |item| {
        const n = stock.get(item).?;
        if (n > 0) try out.print("{s} {d}\n", .{ item, n });
    }
    try out.flush();
}
