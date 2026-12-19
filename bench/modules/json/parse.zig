// Parses 10 MB of JSON into values (std.json.Value); prints the number of users, the sum of their ages and the number of tags.
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const path = try std.fmt.allocPrint(gpa, "{s}/data.json", .{args[1]});
    const text = try std.Io.Dir.cwd().readFileAlloc(io, path, gpa, .unlimited);
    const parsed = try std.json.parseFromSlice(std.json.Value, gpa, text, .{});
    defer parsed.deinit();
    const users = parsed.value.array.items;
    var ages: i64 = 0;
    var tags: usize = 0;
    for (users) |u| {
        ages += u.object.get("age").?.integer;
        tags += u.object.get("tags").?.array.items.len;
    }
    var buf: [256]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), io, &buf);
    try out.interface.print("{d} {d} {d}\n", .{ users.len, ages, tags });
    try out.interface.flush();
}
