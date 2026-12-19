// psort: a[i] = fmix32(i) >> 1 sorted by a parallel merge sort: async tasks of an std.Io.Group (pool of THREADS
// threads) sort the halves (std.sort.pdq below n/THREADS) and merge them with a parallel merge.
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

var grain: usize = 0; // below this many elements, sort and merge serially

/// sorts a, using tmp (same length) as scratch space
fn mergeSort(io: Io, a: []u32, tmp: []u32) void {
    if (a.len <= grain) {
        std.sort.pdq(u32, a, {}, std.sort.asc(u32));
        return;
    }
    const m = a.len / 2;
    var g: Io.Group = .init;
    g.async(io, mergeSort, .{ io, a[0..m], tmp[0..m] });
    mergeSort(io, a[m..], tmp[m..]);
    g.await(io) catch unreachable;
    @memcpy(tmp, a);
    merge(io, tmp[0..m], tmp[m..], a);
}

fn order(key: u32, item: u32) std.math.Order {
    return std.math.order(key, item);
}

/// writes the sorted x and y into out; large merges are split at the middle of the longer input
fn merge(io: Io, x0: []const u32, y0: []const u32, out: []u32) void {
    const x, const y = if (x0.len >= y0.len) .{ x0, y0 } else .{ y0, x0 };
    if (out.len <= grain) {
        var i: usize = 0;
        var j: usize = 0;
        for (out) |*o| {
            if (j >= y.len or (i < x.len and x[i] <= y[j])) {
                o.* = x[i];
                i += 1;
            } else {
                o.* = y[j];
                j += 1;
            }
        }
        return;
    }
    const mx = x.len / 2;
    const my = std.sort.lowerBound(u32, y, x[mx], order);
    var g: Io.Group = .init;
    g.async(io, merge, .{ io, x[0..mx], y[0..my], out[0 .. mx + my] });
    merge(io, x[mx..], y[my..], out[mx + my ..]);
    g.await(io) catch unreachable;
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(usize, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    var threaded: Io.Threaded = .init(init.gpa, .{ .async_limit = .limited(t - 1) });
    defer threaded.deinit();
    const io = threaded.io();

    const a = try init.gpa.alloc(u32, n);
    for (a, 0..) |*v, i| v.* = fmix32(@intCast(i)) >> 1;
    grain = @max(n / t, 8192);
    mergeSort(io, a, try init.gpa.alloc(u32, n));
    var sum: u64 = 0;
    for (a) |v| sum += v;

    var buf: [256]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d} {d} {d} {d} {d} {d}\n", .{ sum, a[0], a[n / 4], a[n / 2], a[3 * n / 4], a[n - 1] });
    try w.interface.flush();
}
