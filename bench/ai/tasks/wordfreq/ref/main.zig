const std = @import("std");

const Entry = struct { word: []const u8, n: usize };

fn before(_: void, a: Entry, b: Entry) bool {
    if (a.n != b.n) return a.n > b.n;
    return std.mem.lessThan(u8, a.word, b.word);
}

pub fn main(init: std.process.Init) !void {
    const gpa = init.arena.allocator();
    const args = try init.minimal.args.toSlice(gpa);
    const n = try std.fmt.parseInt(usize, args[1], 10);
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(gpa, .unlimited);
    var counts: std.StringHashMap(usize) = .init(gpa);
    var i: usize = 0;
    while (i < text.len) {
        if (!std.ascii.isAlphabetic(text[i])) {
            i += 1;
            continue;
        }
        const s = i;
        while (i < text.len and std.ascii.isAlphabetic(text[i])) i += 1;
        const w = try std.ascii.allocLowerString(gpa, text[s..i]);
        const e = try counts.getOrPut(w);
        if (!e.found_existing) e.value_ptr.* = 0;
        e.value_ptr.* += 1;
    }
    var es: std.ArrayList(Entry) = .empty;
    var it = counts.iterator();
    while (it.next()) |e| try es.append(gpa, .{ .word = e.key_ptr.*, .n = e.value_ptr.* });
    std.mem.sort(Entry, es.items, {}, before);
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    for (es.items[0..@min(n, es.items.len)]) |e| try w.interface.print("{s} {d}\n", .{ e.word, e.n });
    try w.interface.flush();
}
