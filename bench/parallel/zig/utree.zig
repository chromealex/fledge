// utree: an irregular tree; an async task of an std.Io.Group (pool of THREADS threads) per child while depth
// k < n - 8, plain recursion below.
const std = @import("std");
const Io = std.Io;

fn fmix32(x0: u32) u32 {
    var x = x0;
    x ^= x >> 16;
    x *%= 0x85EBCA6B;
    x ^= x >> 13;
    x *%= 0xC2B2AE35;
    x ^= x >> 16;
    return x;
}

const Result = struct { nodes: u64 = 0, sum: u64 = 0 };

fn visit(io: Io, id: u32, k: u32, n: u32, res: *Result) void {
    const h = fmix32(id);
    var w = h;
    for (0..100) |r| w = fmix32(w +% @as(u32, @intCast(r)));
    res.* = .{ .nodes = 1, .sum = w };
    if (k >= n) return;
    const kids = h % 5;
    var rs: [4]Result = .{ .{}, .{}, .{}, .{} };
    if (k + 8 >= n) {
        for (0..kids) |c| visit(io, h +% @as(u32, @intCast(c)) +% 1, k + 1, n, &rs[c]);
    } else {
        var g: Io.Group = .init;
        for (0..kids) |c| g.async(io, visit, .{ io, h +% @as(u32, @intCast(c)) +% 1, k + 1, n, &rs[c] });
        g.await(io) catch unreachable;
    }
    for (rs) |r| {
        res.nodes += r.nodes;
        res.sum += r.sum;
    }
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(u32, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    var threaded: Io.Threaded = .init(init.gpa, .{ .async_limit = .limited(t - 1) });
    defer threaded.deinit();
    const io = threaded.io();

    var r: Result = .{};
    visit(io, 1, 0, n, &r);

    var buf: [128]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("nodes {d} sum {d}\n", .{ r.nodes, r.sum });
    try w.interface.flush();
}
