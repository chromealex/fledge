// std.Deque(i32)
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    var d: std.Deque(i32) = .empty;
    defer d.deinit(gpa);
    var sum: i64 = 0;
    for (0..10_000_000) |n| {
        const i: i32 = @intCast(n);
        try d.pushBack(gpa, i);
        if (@mod(i, 3) == 0) try d.pushFront(gpa, i);
        if (@mod(i, 2) == 0) sum += d.popFront() orelse 0;
        if (@mod(i, 5) == 0) sum += d.popBack() orelse 0;
    }
    var buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d} {d}\n", .{ d.len, sum });
    try out.interface.flush();
}
