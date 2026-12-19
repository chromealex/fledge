// psum: sum of the Collatz steps of 1..n; THREADS std.Thread workers take blocks of 4096 from an atomic counter.
const std = @import("std");

const block = 4096;

fn steps(x0: u64) u64 {
    var x = x0;
    var s: u64 = 0;
    while (x != 1) : (s += 1) {
        x = if (x % 2 == 0) x / 2 else 3 * x + 1;
    }
    return s;
}

fn worker(n: u64, next: *std.atomic.Value(u64), total: *std.atomic.Value(u64)) void {
    var local: u64 = 0;
    while (true) {
        const lo = next.fetchAdd(block, .monotonic) + 1;
        if (lo > n) break;
        var i = lo;
        while (i < lo + block and i <= n) : (i += 1) local += steps(i);
    }
    _ = total.fetchAdd(local, .monotonic);
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(u64, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    var next: std.atomic.Value(u64) = .init(0);
    var total: std.atomic.Value(u64) = .init(0);
    const threads = try init.gpa.alloc(std.Thread, t);
    for (threads) |*th| th.* = try std.Thread.spawn(.{}, worker, .{ n, &next, &total });
    for (threads) |th| th.join();

    var buf: [64]u8 = undefined;
    var out = std.Io.File.stdout().writer(init.io, &buf);
    try out.interface.print("{d}\n", .{total.load(.monotonic)});
    try out.interface.flush();
}
