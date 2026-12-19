// wcount: the file is cut into THREADS parts at whitespace; a std.Thread per part counts its words in its own
// std.StringHashMap (keys are slices of the file), and the maps are merged at the end.
const std = @import("std");

const Counts = std.StringHashMap(u64);

fn count(data: []const u8, gpa: std.mem.Allocator, m: *Counts) void {
    m.* = .init(gpa);
    var it = std.mem.tokenizeAny(u8, data, &std.ascii.whitespace);
    while (it.next()) |w| {
        const e = m.getOrPut(w) catch @panic("out of memory");
        e.value_ptr.* = if (e.found_existing) e.value_ptr.* + 1 else 1;
    }
}

const Entry = struct { word: []const u8, count: u64 };

fn before(_: void, a: Entry, b: Entry) bool {
    if (a.count != b.count) return a.count > b.count;
    return std.mem.order(u8, a.word, b.word) == .lt;
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;
    const data = try std.Io.Dir.cwd().readFileAlloc(init.io, args[1], gpa, .unlimited);

    // part boundaries moved forward to the next whitespace
    const cuts = try gpa.alloc(usize, t + 1);
    cuts[0] = 0;
    cuts[t] = data.len;
    for (1..t) |k| {
        var c = @max(data.len * k / t, cuts[k - 1]);
        while (c < data.len and !std.ascii.isWhitespace(data[c])) c += 1;
        cuts[k] = c;
    }
    const maps = try gpa.alloc(Counts, t);
    const threads = try gpa.alloc(std.Thread, t);
    for (threads, 0..) |*th, k| th.* = try std.Thread.spawn(.{}, count, .{ data[cuts[k]..cuts[k + 1]], gpa, &maps[k] });
    for (threads) |th| th.join();

    var all = &maps[0];
    for (maps[1..]) |*m| {
        var it = m.iterator();
        while (it.next()) |e| {
            const r = try all.getOrPut(e.key_ptr.*);
            r.value_ptr.* = if (r.found_existing) r.value_ptr.* + e.value_ptr.* else e.value_ptr.*;
        }
    }
    var list: std.ArrayList(Entry) = .empty;
    var total: u64 = 0;
    var it = all.iterator();
    while (it.next()) |e| {
        try list.append(gpa, .{ .word = e.key_ptr.*, .count = e.value_ptr.* });
        total += e.value_ptr.*;
    }
    std.sort.pdq(Entry, list.items, {}, before);

    var buf: [4096]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("words {d} distinct {d}\n", .{ total, all.count() });
    for (list.items[0..@min(10, list.items.len)]) |e| try w.interface.print("{s} {d}\n", .{ e.word, e.count });
    try w.interface.flush();
}
