// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
const std = @import("std");
const c = @import("c"); // sqlite3.h, translated by zig translate-c (bench/langs.py)

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const path = try std.fmt.allocPrintSentinel(init.arena.allocator(), "{s}/insert-zig.db", .{args[1]}, 0);
    std.Io.Dir.cwd().deleteFile(init.io, path) catch {};
    var db: ?*c.sqlite3 = null;
    if (c.sqlite3_open(path, &db) != c.SQLITE_OK) return error.Open;
    defer _ = c.sqlite3_close(db);
    _ = c.sqlite3_exec(db, "create table users(id integer primary key, name text not null, age int not null, score real not null)", null, null, null);
    _ = c.sqlite3_exec(db, "begin", null, null, null);
    var st: ?*c.sqlite3_stmt = null;
    _ = c.sqlite3_prepare_v2(db, "insert into users(name, age, score) values(?, ?, ?)", -1, &st, null);
    var buf: [32]u8 = undefined;
    var i: i64 = 0;
    while (i < 200000) : (i += 1) {
        const name = try std.fmt.bufPrint(&buf, "user{d}", .{i});
        _ = c.sqlite3_bind_text(st, 1, name.ptr, @intCast(name.len), null); // SQLITE_STATIC: the buffer stays as it is until sqlite3_step
        _ = c.sqlite3_bind_int64(st, 2, 18 + @rem(i, 72));
        _ = c.sqlite3_bind_double(st, 3, @as(f64, @floatFromInt(@rem(i, 10000))) / 100.0);
        if (c.sqlite3_step(st) != c.SQLITE_DONE) return error.Insert;
        _ = c.sqlite3_reset(st);
    }
    _ = c.sqlite3_finalize(st);
    _ = c.sqlite3_exec(db, "commit", null, null, null);
    _ = c.sqlite3_prepare_v2(db, "select count(*) from users", -1, &st, null);
    _ = c.sqlite3_step(st);
    const n = c.sqlite3_column_int64(st, 0);
    _ = c.sqlite3_finalize(st);
    var out_buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &out_buf);
    try out.interface.print("{d}\n", .{n});
    try out.interface.flush();
}
