const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    var csv: std.Io.Writer.Allocating = .init(gpa);
    var x: i64 = 42;
    for (0..1_000_000) |i| {
        x = @mod(x * 1103515245 + 12345, 2147483648);
        try csv.writer.print("{d},item{d},{d}\n", .{ i, @mod(x, 5000), @mod(@divTrunc(x, 5000), 1000) });
    }
    const text = csv.written();
    var buf: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    const out = &stdout.interface;
    try out.print("{d}\n", .{text.len});

    var total: i32 = 0;
    var parts: std.ArrayList([]u8) = .empty;
    var lines = std.mem.splitScalar(u8, std.mem.trim(u8, text, " \t\r\n"), '\n');
    while (lines.next()) |line| {
        var cells: std.ArrayList([]const u8) = .empty;
        defer cells.deinit(gpa);
        var it = std.mem.splitScalar(u8, line, ',');
        while (it.next()) |cell| try cells.append(gpa, cell);
        const price = try std.fmt.parseInt(i32, cells.items[2], 10);
        if (price >= 100) {
            total += price;
            const name = try std.ascii.allocUpperString(gpa, cells.items[1]);
            defer gpa.free(name);
            try parts.append(gpa, try std.mem.concat(gpa, u8, &.{ name, "=", cells.items[2] }));
        }
    }
    const result = try std.mem.join(gpa, ";", parts.items);
    try out.print("{d}\n{d}\n{s}\n", .{ total, result.len, result[0..60] });
    try out.flush();
}
