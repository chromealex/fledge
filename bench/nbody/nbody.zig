const std = @import("std");

const Body = struct { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, m: f64 };

fn advance(bodies: []Body, dt: f64) void {
    for (bodies, 0..) |*a, i| {
        for (bodies[i + 1 ..]) |*b| {
            const dx = a.x - b.x;
            const dy = a.y - b.y;
            const dz = a.z - b.z;
            const d2 = dx * dx + dy * dy + dz * dz;
            const mag = dt / (d2 * @sqrt(d2));
            const mb = b.m * mag;
            const ma = a.m * mag;
            a.vx -= dx * mb;
            a.vy -= dy * mb;
            a.vz -= dz * mb;
            b.vx += dx * ma;
            b.vy += dy * ma;
            b.vz += dz * ma;
        }
    }
    for (bodies) |*a| {
        a.x += dt * a.vx;
        a.y += dt * a.vy;
        a.z += dt * a.vz;
    }
}

fn energy(bodies: []const Body) f64 {
    var e: f64 = 0;
    for (bodies, 0..) |a, i| {
        e += 0.5 * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz);
        for (bodies[i + 1 ..]) |b| {
            const dx = a.x - b.x;
            const dy = a.y - b.y;
            const dz = a.z - b.z;
            e -= a.m * b.m / @sqrt(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}

pub fn main(init: std.process.Init) !void {
    var bodies = [_]Body{
        .{ .x = 0, .y = 0, .z = 0, .vx = -0.0003876634071992132, .vy = -0.0032753590371765707, .vz = 2.3935734080003e-05, .m = 39.47841760435743 },
        .{ .x = 4.841431442464721, .y = -1.1603200440274284, .z = -0.10362204447112311, .vx = 0.606326392995832, .vy = 2.81198684491626, .vz = -0.02521836165988763, .m = 0.03769367487038949 },
        .{ .x = 8.34336671824458, .y = 4.124798564124305, .z = -0.4035234171143214, .vx = -1.0107743461771466, .vy = 1.8256623712304119, .vz = 0.008415761376584154, .m = 0.011286326131968767 },
        .{ .x = 12.894369562139131, .y = -15.111151401698631, .z = -0.22330757889265573, .vx = 1.0827910064415354, .vy = 0.8687130181696082, .vz = -0.010832637401363636, .m = 0.0017237240570597112 },
        .{ .x = 15.379697114850917, .y = -25.919314609987964, .z = 0.17925877295037118, .vx = 0.979090732243898, .vy = 0.5946989986476762, .vz = -0.034755955504078104, .m = 0.0020336868699246304 },
    };
    for (0..5_000_000) |_| advance(&bodies, 0.01);
    var buf: [64]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try stdout.interface.print("{d}\n", .{@as(i64, @intFromFloat(energy(&bodies) * 1e9))});
    try stdout.interface.flush();
}
