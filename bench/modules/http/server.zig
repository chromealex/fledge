// The benchmark server in Zig: std.http.Server, a concurrent task (a thread of std.Io.Threaded) per connection,
// std.json for the items. Usage: server PORT
const std = @import("std");
const Io = std.Io;

const Item = struct { id: i64, name: []const u8, price: f64, tags: []const []const u8 };

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const io = init.io;
    const address = try Io.net.IpAddress.parse("0.0.0.0", try std.fmt.parseInt(u16, args[1], 10));
    var server = try address.listen(io, .{ .reuse_address = true, .kernel_backlog = 1024 });
    var group: Io.Group = .init;
    defer group.cancel(io);
    while (true) {
        const stream = try server.accept(io);
        group.concurrent(io, serve, .{ io, init.gpa, stream }) catch stream.close(io);
    }
}

fn serve(io: Io, gpa: std.mem.Allocator, stream: Io.net.Stream) void {
    defer stream.close(io);
    var in_buf: [8192]u8 = undefined;
    var out_buf: [8192]u8 = undefined;
    var reader = stream.reader(io, &in_buf);
    var writer = stream.writer(io, &out_buf);
    var http = std.http.Server.init(&reader.interface, &writer.interface);
    var arena = std.heap.ArenaAllocator.init(gpa);
    defer arena.deinit();
    while (true) {
        var request = http.receiveHead() catch return;
        handle(arena.allocator(), &request) catch return;
        _ = arena.reset(.retain_capacity);
    }
}

fn handle(a: std.mem.Allocator, request: *std.http.Server.Request) !void {
    const target = request.head.target;
    const path = target[0 .. std.mem.indexOfScalar(u8, target, '?') orelse target.len];
    if (!std.mem.eql(u8, path, "/items")) {
        return request.respond("Hello, World!", .{ .extra_headers = &.{.{ .name = "content-type", .value = "text/plain" }} });
    }
    var n: usize = 10;
    if (std.mem.indexOf(u8, target, "n=")) |i| {
        const rest = target[i + 2 ..];
        n = std.fmt.parseInt(usize, rest[0 .. std.mem.indexOfScalar(u8, rest, '&') orelse rest.len], 10) catch 10;
    }
    const items = try a.alloc(Item, n);
    for (items, 0..) |*item, i| {
        item.* = .{ .id = @intCast(i), .name = try std.fmt.allocPrint(a, "item {d}", .{i}), .price = @as(f64, @floatFromInt(i)) * 1.5, .tags = &.{ "a", "b" } };
    }
    var body: Io.Writer.Allocating = .init(a);
    try std.json.Stringify.value(items, .{}, &body.writer);
    try request.respond(body.written(), .{ .extra_headers = &.{.{ .name = "content-type", .value = "application/json" }} });
}
