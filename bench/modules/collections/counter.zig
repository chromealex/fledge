// std.AutoHashMap(i32, i32)
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    var c = std.AutoHashMap(i32, i32).init(gpa);
    defer c.deinit();
    var x: i64 = 1;
    for (0..5_000_000) |_| {
        x = @mod(x * 48271, 2147483647);
        const e = try c.getOrPut(@intCast(@mod(x, 100_000)));
        if (!e.found_existing) e.value_ptr.* = 0;
        e.value_ptr.* += 1;
    }
    var counts: std.ArrayList(i32) = .empty;
    defer counts.deinit(gpa);
    var it = c.valueIterator();
    while (it.next()) |n| try counts.append(gpa, n.*);
    std.mem.sort(i32, counts.items, {}, std.sort.desc(i32));
    var buf: [128]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d}", .{c.count()});
    for (counts.items[0..5]) |n| try out.interface.print(" {d}", .{n});
    try out.interface.print("\n", .{});
    try out.interface.flush();
}
