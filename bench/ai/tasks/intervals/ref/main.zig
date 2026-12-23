const std = @import("std");

const Iv = struct { a: i64, b: i64 };

fn lt(_: void, x: Iv, y: Iv) bool {
    return x.a < y.a or (x.a == y.a and x.b < y.b);
}

pub fn main(init: std.process.Init) !void {
    const al = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(al, .unlimited);
    var ivs: std.ArrayList(Iv) = .empty;
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        var t = std.mem.tokenizeAny(u8, line, " \t\r");
        const x = t.next() orelse continue;
        const y = t.next() orelse continue;
        try ivs.append(al, .{ .a = try std.fmt.parseInt(i64, x, 10), .b = try std.fmt.parseInt(i64, y, 10) });
    }
    std.mem.sort(Iv, ivs.items, {}, lt);
    var merged: std.ArrayList(Iv) = .empty;
    for (ivs.items) |iv| {
        if (merged.items.len > 0 and iv.a <= merged.items[merged.items.len - 1].b) {
            const last = &merged.items[merged.items.len - 1];
            last.b = @max(last.b, iv.b);
        } else {
            try merged.append(al, iv);
        }
    }
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    var total: i64 = 0;
    for (merged.items) |m| {
        try w.interface.print("{d} {d}\n", .{ m.a, m.b });
        total += m.b - m.a;
    }
    try w.interface.print("total {d}\n", .{total});
    try w.interface.flush();
}
