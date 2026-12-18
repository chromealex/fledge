const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    const xs = try gpa.alloc(i32, 5_000_000);
    defer gpa.free(xs);
    for (xs, 0..) |*x, i| x.* = @intCast(@rem(@as(i64, @intCast(i)) * 7919, 1000003));
    var total: i64 = 0;
    var r: i32 = 1;
    while (r < 21) : (r += 1) {
        const low = r * 40000;
        for (xs) |x| {
            if (x > low) total += @mod(x * r, 1000);
        }
    }
    var buf: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try stdout.interface.print("{d}\n", .{total});
    try stdout.interface.flush();
}
