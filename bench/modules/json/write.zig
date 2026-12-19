// Reads 10 MB of JSON into structs and writes them back as compact JSON (std.json); prints its size in bytes.
const std = @import("std");

const Address = struct {
    city: []const u8,
    zip: []const u8,
    line: []const u8,
};

const User = struct {
    id: i64,
    name: []const u8,
    email: []const u8,
    age: i32,
    score: f64,
    active: bool,
    tags: []const []const u8,
    address: Address,
    note: ?[]const u8,
};

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const path = try std.fmt.allocPrint(gpa, "{s}/data.json", .{args[1]});
    const text = try std.Io.Dir.cwd().readFileAlloc(io, path, gpa, .unlimited);
    const parsed = try std.json.parseFromSlice([]User, gpa, text, .{});
    defer parsed.deinit();
    const json = try std.json.Stringify.valueAlloc(gpa, parsed.value, .{});
    var buf: [256]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), io, &buf);
    try out.interface.print("{d}\n", .{json.len});
    try out.interface.flush();
}
