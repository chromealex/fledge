const std = @import("std");

fn fib(n: i32) i32 {
    return if (n < 2) n else fib(n - 1) + fib(n - 2);
}

pub fn main() !void {
    const n = try std.fmt.parseInt(i32, "42", 10);
    std.debug.print("{d}\n", .{fib(n)});
}
