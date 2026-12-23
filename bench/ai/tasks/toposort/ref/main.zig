const std = @import("std");

fn order(_: void, a: []const u8, b: []const u8) std.math.Order {
    return std.mem.order(u8, a, b);
}

const Node = struct {
    deps: std.StringHashMap(void),
    users: std.ArrayList([]const u8) = .empty,
    waiting: usize = 0,
};

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var nodes: std.StringHashMap(*Node) = .init(a);
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        if (std.mem.trim(u8, line, " \t\r").len == 0) continue;
        const c = std.mem.indexOfScalar(u8, line, ':').?;
        const name = std.mem.trim(u8, line[0..c], " \t\r");
        const n = try get(a, &nodes, name);
        var ds = std.mem.tokenizeAny(u8, line[c + 1 ..], " \t\r");
        while (ds.next()) |d| {
            _ = try get(a, &nodes, d);
            try n.deps.put(d, {});
        }
    }
    var ready: std.PriorityQueue([]const u8, void, order) = .empty;
    var it = nodes.iterator();
    while (it.next()) |e| {
        const n = e.value_ptr.*;
        n.waiting = n.deps.count();
        var di = n.deps.keyIterator();
        while (di.next()) |d| try nodes.get(d.*).?.users.append(a, e.key_ptr.*);
        if (n.waiting == 0) try ready.push(a, e.key_ptr.*);
    }
    var out: std.ArrayList([]const u8) = .empty;
    while (ready.pop()) |name| {
        try out.append(a, name);
        for (nodes.get(name).?.users.items) |u| {
            const un = nodes.get(u).?;
            un.waiting -= 1;
            if (un.waiting == 0) try ready.push(a, u);
        }
    }
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    if (out.items.len != nodes.count()) {
        try w.interface.print("cycle\n", .{});
    } else {
        for (out.items) |n| try w.interface.print("{s}\n", .{n});
    }
    try w.interface.flush();
}

fn get(a: std.mem.Allocator, nodes: *std.StringHashMap(*Node), name: []const u8) !*Node {
    const e = try nodes.getOrPut(name);
    if (!e.found_existing) {
        const n = try a.create(Node);
        n.* = .{ .deps = .init(a) };
        e.value_ptr.* = n;
    }
    return e.value_ptr.*;
}
