const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const limit: i32 = 5_000_000;
    var best: i32 = 0;
    var best_n: i32 = 0;
    var i: i32 = 1;
    while (i < limit) : (i += 1) {
        var n: i64 = i;
        var steps: i32 = 0;
        while (n != 1) {
            n = if (n & 1 == 0) n >> 1 else 3 * n + 1;
            steps += 1;
        }
        if (steps > best) {
            best = steps;
            best_n = i;
        }
    }
    var buf: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try stdout.interface.print("{d}\n", .{best_n});
    try stdout.interface.flush();
}
