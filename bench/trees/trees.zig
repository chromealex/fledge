const std = @import("std");

const Tree = struct { kids: ?*[2]Tree };

fn build(gpa: std.mem.Allocator, depth: i32) !Tree {
    if (depth == 0) return .{ .kids = null };
    const kids = try gpa.create([2]Tree);
    kids.* = .{ try build(gpa, depth - 1), try build(gpa, depth - 1) };
    return .{ .kids = kids };
}

fn free(gpa: std.mem.Allocator, t: Tree) void {
    if (t.kids) |k| {
        free(gpa, k[0]);
        free(gpa, k[1]);
        gpa.destroy(k);
    }
}

fn size(t: Tree) i32 {
    const k = t.kids orelse return 1;
    return 1 + size(k[0]) + size(k[1]);
}

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    var buf: [4096]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    const out = &stdout.interface;
    const top: i32 = 16;
    const long = try build(gpa, top);
    defer free(gpa, long);
    var depth: i32 = 4;
    while (depth <= top) : (depth += 4) {
        const rounds = @as(i32, 1) << @intCast(top - depth + 4);
        var total: i32 = 0;
        for (0..@intCast(rounds)) |_| {
            const t = try build(gpa, depth);
            total += size(t);
            free(gpa, t);
        }
        try out.print("{d} trees of depth {d}: {d}\n", .{ rounds, depth, total });
    }
    try out.print("{d}\n", .{size(long)});
    try out.flush();
}
