// std.PriorityQueue(i32) (a min-heap)
const std = @import("std");

fn lessThan(_: void, a: i32, b: i32) std.math.Order {
    return std.math.order(a, b);
}

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    var h: std.PriorityQueue(i32, void, lessThan) = .empty;
    defer h.deinit(gpa);
    var x: i64 = 1;
    var sum: i64 = 0;
    for (0..2_000_000) |i| {
        x = @mod(x * 48271, 2147483647);
        try h.push(gpa, @intCast(@mod(x, 1_000_000_000)));
        if (i % 2 == 1) sum += h.pop() orelse 0;
    }
    var prev: i32 = -1;
    var sorted = true;
    while (h.pop()) |v| {
        if (v < prev) sorted = false;
        prev = v;
        sum += v;
    }
    var buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d} {}\n", .{ sum, sorted });
    try out.interface.flush();
}
