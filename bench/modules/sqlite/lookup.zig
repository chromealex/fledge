// 100,000 lookups of a row by its key; prints the sum of the ages found.
const std = @import("std");
const c = @import("c"); // sqlite3.h, translated by zig translate-c (bench/langs.py)

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const path = try std.fmt.allocPrintSentinel(init.arena.allocator(), "{s}/users.db", .{args[1]}, 0);
    var db: ?*c.sqlite3 = null;
    if (c.sqlite3_open(path, &db) != c.SQLITE_OK) return error.Open;
    defer _ = c.sqlite3_close(db);
    var st: ?*c.sqlite3_stmt = null;
    _ = c.sqlite3_prepare_v2(db, "select age from users where id = ?", -1, &st, null);
    defer _ = c.sqlite3_finalize(st);
    var ages: i64 = 0;
    var i: i64 = 0;
    while (i < 100000) : (i += 1) {
        _ = c.sqlite3_bind_int64(st, 1, 1 + @rem(i * 7919, 200000));
        if (c.sqlite3_step(st) != c.SQLITE_ROW) return error.Lookup;
        ages += c.sqlite3_column_int64(st, 0);
        _ = c.sqlite3_reset(st);
    }
    var out_buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &out_buf);
    try out.interface.print("{d}\n", .{ages});
    try out.interface.flush();
}
