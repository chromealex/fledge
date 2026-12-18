const std = @import("std");

fn word(gpa: std.mem.Allocator, start: i32) ![]u8 {
    var s: std.ArrayList(u8) = .empty;
    var n = start;
    while (true) {
        try s.append(gpa, @intCast('a' + @mod(n, 26)));
        n = @divTrunc(n, 26);
        if (n == 0) return s.toOwnedSlice(gpa);
    }
}

const Entry = struct { w: []const u8, n: i32 };

fn before(_: void, a: Entry, b: Entry) bool {
    if (a.n != b.n) return a.n > b.n;
    return std.mem.order(u8, a.w, b.w) == .lt;
}

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    var words: std.ArrayList([]u8) = .empty;
    var x: i64 = 42;
    for (0..3_000_000) |_| {
        x = @mod(x * 1103515245 + 12345, 2147483648);
        try words.append(gpa, try word(gpa, @intCast(@rem(@divTrunc(x, 64), 300) * @rem(@divTrunc(x, 65536), 300))));
    }
    const text = try std.mem.join(gpa, " ", words.items);

    var counts: std.StringHashMapUnmanaged(i32) = .empty;
    var it = std.mem.splitScalar(u8, text, ' ');
    while (it.next()) |w| {
        const e = try counts.getOrPut(gpa, w);
        if (!e.found_existing) e.value_ptr.* = 0;
        e.value_ptr.* += 1;
    }
    var top: std.ArrayList(Entry) = .empty;
    var ci = counts.iterator();
    while (ci.next()) |e| try top.append(gpa, .{ .w = e.key_ptr.*, .n = e.value_ptr.* });
    std.mem.sort(Entry, top.items, {}, before);

    var buf: [4096]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    const out = &stdout.interface;
    try out.print("{d}\n", .{top.items.len});
    for (top.items[0..10]) |e| try out.print("{s} {d}\n", .{ e.w, e.n });
    try out.flush();
}
