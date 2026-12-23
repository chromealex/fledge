const std = @import("std");

const months = [12]i64{ 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 };

fn leap(y: i64) bool {
    return @mod(y, 4) == 0 and (@mod(y, 100) != 0 or @mod(y, 400) == 0);
}

fn days(date: []const u8) !i64 {
    var it = std.mem.splitScalar(u8, date, '-');
    const y = try std.fmt.parseInt(i64, it.next().?, 10);
    const m = try std.fmt.parseInt(i64, it.next().?, 10);
    const d = try std.fmt.parseInt(i64, it.next().?, 10);
    var n: i64 = 0;
    var year: i64 = 1;
    while (year < y) : (year += 1) n += if (leap(year)) 366 else 365;
    var month: i64 = 1;
    while (month < m) : (month += 1) {
        n += months[@intCast(month - 1)];
        if (month == 2 and leap(y)) n += 1;
    }
    return n + d - 1;
}

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |raw| {
        const line = std.mem.trim(u8, raw, " \t\r");
        if (line.len == 0) continue;
        var ds = std.mem.tokenizeAny(u8, line, " \t");
        const first = try days(ds.next().?);
        const second = try days(ds.next().?);
        try w.interface.print("{d}\n", .{second - first});
    }
    try w.interface.flush();
}
