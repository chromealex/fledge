// pipe: producer -> THREADS workers (mix) -> collector over two bounded std.Io.Queue(u32) of 1024; the producer
// and the workers are concurrent tasks of an std.Io.Threaded group.
const std = @import("std");
const Io = std.Io;

fn mix(x: u32) u32 {
    var h = x;
    for (0..100) |_| h = h *% 1664525 +% 1013904223;
    return h;
}

fn produce(io: Io, n: u32, in: *Io.Queue(u32)) void {
    for (0..n) |i| in.putOneUncancelable(io, @intCast(i)) catch unreachable;
    in.close(io);
}

fn work(io: Io, in: *Io.Queue(u32), out: *Io.Queue(u32)) void {
    while (in.getOneUncancelable(io)) |x| {
        out.putOneUncancelable(io, mix(x)) catch unreachable;
    } else |_| {}
}

pub fn main(init: std.process.Init) !void {
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    const n = try std.fmt.parseInt(u32, args[1], 10);
    const t = std.fmt.parseInt(usize, init.environ_map.get("THREADS") orelse "28", 10) catch 28;

    var threaded: Io.Threaded = .init(init.gpa, .{ .concurrent_limit = .limited(t + 1) });
    defer threaded.deinit();
    const io = threaded.io();

    var in_buf: [1024]u32 = undefined;
    var out_buf: [1024]u32 = undefined;
    var in: Io.Queue(u32) = .init(&in_buf);
    var out: Io.Queue(u32) = .init(&out_buf);
    var group: Io.Group = .init;
    try group.concurrent(io, produce, .{ io, n, &in });
    for (0..t) |_| try group.concurrent(io, work, .{ io, &in, &out });

    var total: u64 = 0;
    for (0..n) |_| total += try out.getOne(io);
    try group.await(io);

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{total});
    try w.interface.flush();
}
