const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    const n: usize = 800;
    const a = try gpa.alloc(f64, n * n);
    const b = try gpa.alloc(f64, n * n);
    const c = try gpa.alloc(f64, n * n);
    defer for ([_][]f64{ a, b, c }) |m| gpa.free(m);
    for (a, b, 0..) |*x, *y, i| {
        x.* = @floatFromInt(i % 7);
        y.* = @floatFromInt(i % 5);
    }
    @memset(c, 0);
    for (0..n) |i| {
        const row = c[i * n .. (i + 1) * n];
        for (0..n) |k| {
            const x = a[i * n + k];
            for (row, b[k * n .. (k + 1) * n]) |*r, y| r.* += x * y;
        }
    }
    var sum: f64 = 0;
    for (c) |v| sum += v;
    var buf: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try stdout.interface.print("{d}\n", .{@as(i64, @intFromFloat(sum))});
    try stdout.interface.flush();
}
