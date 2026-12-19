// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
const std = @import("std");
const c = @import("c"); // sqlite3.h, translated by zig translate-c (bench/langs.py)

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const path = try std.fmt.allocPrintSentinel(init.arena.allocator(), "{s}/users.db", .{args[1]}, 0);
    var db: ?*c.sqlite3 = null;
    if (c.sqlite3_open(path, &db) != c.SQLITE_OK) return error.Open;
    defer _ = c.sqlite3_close(db);
    var ages: i64 = 0;
    var names: usize = 0;
    var score: f64 = 0;
    for (0..5) |_| {
        var st: ?*c.sqlite3_stmt = null;
        _ = c.sqlite3_prepare_v2(db, "select id, name, age, score from users", -1, &st, null);
        while (c.sqlite3_step(st) == c.SQLITE_ROW) {
            const name = std.mem.span(c.sqlite3_column_text(st, 1));
            names += name.len;
            ages += c.sqlite3_column_int64(st, 2);
            score += c.sqlite3_column_double(st, 3);
        }
        _ = c.sqlite3_finalize(st);
    }
    var out_buf: [128]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &out_buf);
    try out.interface.print("{d}\n{d}\n{d}\n", .{ ages, names, @as(i64, @intFromFloat(score)) });
    try out.interface.flush();
}
