const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const a = init.arena.allocator();
    var ib: [4096]u8 = undefined;
    var r: std.Io.File.Reader = .init(.stdin(), init.io, &ib);
    const text = try r.interface.allocRemaining(a, .unlimited);
    var lines = std.mem.splitScalar(u8, text, '\n');
    var first = std.mem.tokenizeAny(u8, lines.next().?, " \t\r");
    const w = try std.fmt.parseInt(usize, first.next().?, 10);
    const h = try std.fmt.parseInt(usize, first.next().?, 10);
    const g = try a.alloc([]const u8, h);
    for (g) |*row| row.* = lines.next().?;
    const dist = try a.alloc(i64, w * h);
    @memset(dist, -1);
    var q: std.ArrayList(usize) = .empty;
    for (0..h) |y| {
        for (0..w) |x| {
            if (g[y][x] == 'S') {
                dist[y * w + x] = 0;
                try q.append(a, y * w + x);
            }
        }
    }
    var answer: i64 = -1;
    var head: usize = 0;
    while (head < q.items.len) : (head += 1) {
        const c = q.items[head];
        const x = c % w;
        const y = c / w;
        if (g[y][x] == 'E') {
            answer = dist[c];
            break;
        }
        const ns = [4][2]isize{ .{ 1, 0 }, .{ -1, 0 }, .{ 0, 1 }, .{ 0, -1 } };
        for (ns) |d| {
            const nx = @as(isize, @intCast(x)) + d[0];
            const ny = @as(isize, @intCast(y)) + d[1];
            if (nx < 0 or ny < 0 or nx >= w or ny >= h) continue;
            const ux: usize = @intCast(nx);
            const uy: usize = @intCast(ny);
            if (g[uy][ux] != '#' and dist[uy * w + ux] < 0) {
                dist[uy * w + ux] = dist[c] + 1;
                try q.append(a, uy * w + ux);
            }
        }
    }
    var ob: [64]u8 = undefined;
    var wr: std.Io.File.Writer = .init(.stdout(), init.io, &ob);
    try wr.interface.print("{d}\n", .{answer});
    try wr.interface.flush();
}
