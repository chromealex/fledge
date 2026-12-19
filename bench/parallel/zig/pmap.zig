// pmap: out[i] = floor(sqrt(i)) for i < n filled by THREADS std.Thread workers (one chunk each), which also
// sum their chunk.
const std = @import("std");

fn fill(out: []u32, lo: usize, sum: *u64) void {
    var s: u64 = 0;
    for (out, lo..) |*slot, i| {
        slot.* = @intFromFloat(@sqrt(@as(f64, @floatFromInt(i))));
    }
    for (out) |v| s += v;
    sum.* = s;
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(usize, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    const out = try init.gpa.alloc(u32, n);
    const sums = try init.gpa.alloc(u64, t);
    const threads = try init.gpa.alloc(std.Thread, t);
    for (threads, 0..) |*th, k| {
        const lo = n * k / t;
        const hi = n * (k + 1) / t;
        th.* = try std.Thread.spawn(.{}, fill, .{ out[lo..hi], lo, &sums[k] });
    }
    for (threads) |th| th.join();
    var total: u64 = 0;
    for (sums) |s| total += s;

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{total});
    try w.interface.flush();
}
