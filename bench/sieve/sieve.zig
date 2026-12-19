const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    const n: i32 = 50_000_000;
    const composite = try gpa.alloc(bool, n + 1);
    defer gpa.free(composite);
    @memset(composite, false);
    var count: i32 = 0;
    var i: i32 = 2;
    while (i <= n) : (i += 1) {
        if (!composite[@intCast(i)]) {
            count += 1;
            var j: i64 = @as(i64, i) * i;
            while (j <= n) : (j += i) composite[@intCast(j)] = true;
        }
    }
    var buf: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try stdout.interface.print("{d}\n", .{count});
    try stdout.interface.flush();
}
