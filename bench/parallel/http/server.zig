// The http workload in Zig: std.http.Server, THREADS std.Thread workers accepting on one listener, each serving
// its connection (blocking, keep-alive) until the client closes it. Usage: server PORT
const std = @import("std");
const Io = std.Io;

fn worker(io: Io, server: *Io.net.Server) void {
    var in_buf: [8192]u8 = undefined;
    var out_buf: [1024]u8 = undefined;
    while (true) {
        const stream = server.accept(io) catch continue;
        defer stream.close(io);
        var reader = stream.reader(io, &in_buf);
        var writer = stream.writer(io, &out_buf);
        var http = std.http.Server.init(&reader.interface, &writer.interface);
        while (true) {
            var request = http.receiveHead() catch break;
            request.respond("Hello, World!", .{
                .extra_headers = &.{.{ .name = "content-type", .value = "text/plain" }},
            }) catch break;
        }
    }
}

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const port = try std.fmt.parseInt(u16, args[1], 10);
    const threads = if (init.environ_map.get("THREADS")) |t| try std.fmt.parseInt(usize, t, 10) else 28;
    const address = try Io.net.IpAddress.parse("127.0.0.1", port);
    var server = try address.listen(io, .{ .reuse_address = true, .kernel_backlog = 1024 });
    const pool = try init.arena.allocator().alloc(std.Thread, threads);
    for (pool) |*t| t.* = try std.Thread.spawn(.{}, worker, .{ io, &server });
    for (pool) |t| t.join();
}
