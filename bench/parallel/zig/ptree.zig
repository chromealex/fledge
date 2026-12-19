// ptree: 10 times build a binary tree of depth n and count its nodes with fork-join: the left subtree is an
// async task of an std.Io.Group (pool of THREADS threads) while depth k < n - 8, plain recursion below.
const std = @import("std");
const Io = std.Io;

const Node = struct { left: ?*Node = null, right: ?*Node = null };
const cut = 8; // fork while the remaining depth is above this

fn build(io: Io, gpa: std.mem.Allocator, d: u32, res: *?*Node) void {
    const node = gpa.create(Node) catch @panic("out of memory");
    node.* = .{};
    if (d > 0) {
        if (d > cut) {
            var g: Io.Group = .init;
            g.async(io, build, .{ io, gpa, d - 1, &node.left });
            build(io, gpa, d - 1, &node.right);
            g.await(io) catch unreachable;
        } else {
            build(io, gpa, d - 1, &node.left);
            build(io, gpa, d - 1, &node.right);
        }
    }
    res.* = node;
}

fn count(io: Io, node: *Node, d: u32, res: *u64) void {
    const left = node.left orelse {
        res.* = 1;
        return;
    };
    var l: u64 = 0;
    var r: u64 = 0;
    if (d > cut) {
        var g: Io.Group = .init;
        g.async(io, count, .{ io, left, d - 1, &l });
        count(io, node.right.?, d - 1, &r);
        g.await(io) catch unreachable;
    } else {
        count(io, left, d - 1, &l);
        count(io, node.right.?, d - 1, &r);
    }
    res.* = 1 + l + r;
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(u32, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    var threaded: Io.Threaded = .init(init.gpa, .{ .async_limit = .limited(t - 1) });
    defer threaded.deinit();
    const io = threaded.io();

    var total: u64 = 0;
    for (0..10) |_| {
        // each tree lives in its own arena, freed after counting
        var arena: std.heap.ArenaAllocator = .init(std.heap.page_allocator);
        defer arena.deinit();
        var root: ?*Node = null;
        build(io, arena.allocator(), n, &root);
        var c: u64 = 0;
        count(io, root.?, n, &c);
        total += c;
    }

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{total});
    try w.interface.flush();
}
