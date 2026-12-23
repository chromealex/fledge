const std = @import("std");
const Words = std.ArrayList([]const u8);

fn justify(a: std.mem.Allocator, out: *std.ArrayList(u8), words: []const []const u8, width: usize) !void {
    var lines: std.ArrayList(Words) = .empty;
    try lines.append(a, .empty);
    var size: usize = 0;
    for (words) |w| {
        if (lines.items[lines.items.len - 1].items.len > 0 and size + 1 + w.len > width) {
            try lines.append(a, .empty);
            size = 0;
        }
        const line = &lines.items[lines.items.len - 1];
        size += w.len + @as(usize, if (line.items.len > 0) 1 else 0);
        try line.append(a, w);
    }
    for (lines.items, 0..) |l, i| {
        if (i > 0) try out.append(a, '\n');
        if (i == lines.items.len - 1 or l.items.len == 1) {
            try out.appendSlice(a, try std.mem.join(a, " ", l.items));
            continue;
        }
        const gaps = l.items.len - 1;
        var spaces = width;
        for (l.items) |w| spaces -= w.len;
        for (0..gaps) |j| {
            try out.appendSlice(a, l.items[j]);
            const n = spaces / gaps + @as(usize, if (j < spaces % gaps) 1 else 0);
            try out.appendNTimes(a, ' ', n);
        }
        try out.appendSlice(a, l.items[gaps]);
    }
}

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    const args = try init.minimal.args.toSlice(a);
    const width = try std.fmt.parseInt(usize, args[1], 10);
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var out: std.ArrayList(u8) = .empty;
    var cur: Words = .empty;
    var paras: usize = 0;
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (true) {
        const next = lines.next();
        var count: usize = 0;
        if (next) |line| {
            var ws = std.mem.tokenizeAny(u8, line, " \t\r");
            while (ws.next()) |w| {
                try cur.append(a, w);
                count += 1;
            }
        }
        if (count == 0 and cur.items.len > 0) {
            if (paras > 0) try out.appendSlice(a, "\n\n");
            try justify(a, &out, cur.items, width);
            paras += 1;
            cur.clearRetainingCapacity();
        }
        if (next == null) break;
    }
    if (paras > 0) try out.append(a, '\n');
    var ob: [4096]u8 = undefined;
    var w: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    try w.interface.writeAll(out.items);
    try w.interface.flush();
}
