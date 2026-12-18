const std = @import("std");

const Person = struct { id: i32, score: i32, name: []const u8 };

fn check(people: []const Person) i64 {
    var h: i64 = 0;
    for (people) |p| h = @mod(h * 31 + p.id, 1000000007);
    return h;
}

fn byScore(_: void, a: Person, b: Person) bool {
    return a.score > b.score;
}

fn byName(_: void, a: Person, b: Person) bool {
    return std.mem.order(u8, a.name, b.name) == .lt;
}

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator;
    var people: std.ArrayList(Person) = .empty;
    var x: i64 = 42;
    for (0..1_000_000) |id| {
        x = @mod(x * 1103515245 + 12345, 2147483648);
        try people.append(gpa, .{
            .id = @intCast(id),
            .score = @intCast(@mod(@divTrunc(x, 1024), 100000)),
            .name = try std.fmt.allocPrint(gpa, "user{d}", .{@mod(x, 900000)}),
        });
    }
    var buf: [256]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    const out = &stdout.interface;
    std.sort.block(Person, people.items, {}, byScore); // stable
    try out.print("{d}\n", .{check(people.items)});
    std.sort.block(Person, people.items, {}, byName);
    try out.print("{d}\n", .{check(people.items)});
    try out.flush();
}
