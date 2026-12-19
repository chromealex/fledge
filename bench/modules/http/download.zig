// Downloads URL N times with std.http.Client and prints the bytes. Usage: download URL N
const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    var client: std.http.Client = .{ .allocator = init.gpa, .io = init.io };
    defer client.deinit();
    var total: usize = 0;
    for (0..try std.fmt.parseInt(usize, args[2], 10)) |_| {
        var body: std.Io.Writer.Allocating = .init(init.gpa);
        defer body.deinit();
        const r = try client.fetch(.{ .location = .{ .url = args[1] }, .response_writer = &body.writer });
        if (r.status != .ok) return error.BadStatus;
        total += body.written().len;
    }
    var buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d}\n", .{total});
    try out.interface.flush();
}
