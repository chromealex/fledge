// std.AutoHashMap(i32, void)
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    var s = std.AutoHashMap(i32, void).init(gpa);
    defer s.deinit();
    var x: i64 = 1;
    for (0..2_000_000) |_| {
        x = @mod(x * 48271, 2147483647);
        try s.put(@intCast(@mod(x, 1_000_000)), {});
    }
    var hits: usize = 0;
    for (0..2_000_000) |_| {
        x = @mod(x * 48271, 2147483647);
        if (s.contains(@intCast(@mod(x, 1_000_000)))) hits += 1;
    }
    for (0..500_000) |_| {
        x = @mod(x * 48271, 2147483647);
        _ = s.remove(@intCast(@mod(x, 1_000_000)));
    }
    var buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d} {d}\n", .{ s.count(), hits });
    try out.interface.flush();
}
