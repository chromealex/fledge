// No LRU in std: a hash map to slots of a doubly linked list in arrays, as in Rust and Fledge.
// An array hash map: std.AutoHashMap keeps a tombstone per removed key and took 11 s here
const std = @import("std");

const Lru = struct {
    gpa: std.mem.Allocator,
    cap: usize,
    idx: std.AutoArrayHashMapUnmanaged(i32, usize) = .empty,
    keys: std.ArrayList(i32) = .empty,
    vals: std.ArrayList(i32) = .empty,
    prev: std.ArrayList(isize) = .empty,
    next: std.ArrayList(isize) = .empty,
    head: isize = -1,
    tail: isize = -1,

    fn unlink(l: *Lru, i: usize) void {
        const p = l.prev.items[i];
        const n = l.next.items[i];
        if (p >= 0) l.next.items[@intCast(p)] = n else l.head = n;
        if (n >= 0) l.prev.items[@intCast(n)] = p else l.tail = p;
    }

    fn front(l: *Lru, i: usize) void {
        l.prev.items[i] = -1;
        l.next.items[i] = l.head;
        if (l.head >= 0) l.prev.items[@intCast(l.head)] = @intCast(i);
        l.head = @intCast(i);
        if (l.tail < 0) l.tail = @intCast(i);
    }

    fn get(l: *Lru, k: i32) ?i32 {
        const i = l.idx.get(k) orelse return null;
        if (l.head != i) {
            l.unlink(i);
            l.front(i);
        }
        return l.vals.items[i];
    }

    fn put(l: *Lru, k: i32, v: i32) !void {
        if (l.idx.get(k)) |i| {
            l.vals.items[i] = v;
            if (l.head != i) {
                l.unlink(i);
                l.front(i);
            }
            return;
        }
        if (l.idx.count() >= l.cap) {
            const t: usize = @intCast(l.tail);
            l.unlink(t);
            _ = l.idx.swapRemove(l.keys.items[t]);
            l.keys.items[t] = k;
            l.vals.items[t] = v;
            try l.idx.put(l.gpa, k, t);
            l.front(t);
            return;
        }
        const j = l.keys.items.len;
        try l.keys.append(l.gpa, k);
        try l.vals.append(l.gpa, v);
        try l.prev.append(l.gpa, -1);
        try l.next.append(l.gpa, -1);
        try l.idx.put(l.gpa, k, j);
        l.front(j);
    }
};

pub fn main(init: std.process.Init) !void {
    const gpa = std.heap.smp_allocator; // init.gpa checks every allocation in ReleaseSafe
    var l = Lru{ .gpa = gpa, .cap = 50_000 };
    var x: i64 = 1;
    var hits: usize = 0;
    for (0..3_000_000) |i| {
        x = @mod(x * 48271, 2147483647);
        const k: i32 = @intCast(@mod(x, 100_000));
        if (l.get(k) != null) {
            hits += 1;
        } else {
            try l.put(k, @intCast(i));
        }
    }
    var buf: [64]u8 = undefined;
    var out: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    try out.interface.print("{d} {d}\n", .{ l.idx.count(), hits });
    try out.interface.flush();
}
