//! Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
const std = @import("std");
const table = @import("table.zig");
const Allocator = std.mem.Allocator;

// ---- random numbers and words ----
pub const Rng = struct {
    state: i64 = 12345, // the fixed start state of the benchmark
    const syllables = [_][]const u8{ "ka", "lo", "mi", "ra", "to", "ne", "su", "vi", "de", "po", "ri", "an", "el", "or", "us", "ix" };

    /// next raw value, 0 .. 2^31-1
    pub fn next(r: *Rng) i64 {
        r.state = @rem(r.state * 1103515245 + 12345, 2147483648);
        return r.state;
    }

    /// a value in 0 .. n-1
    pub fn rand(r: *Rng, n: i32) i32 {
        return @intCast(@rem(@divTrunc(r.next(), 256), n));
    }

    /// k random syllables, the first letter in upper case
    pub fn word(r: *Rng, a: Allocator, k: i32) ![]u8 {
        var w: std.ArrayList(u8) = .empty;
        for (0..@intCast(k)) |_| try w.appendSlice(a, syllables[@intCast(r.rand(16))]);
        w.items[0] = std.ascii.toUpper(w.items[0]);
        return w.items;
    }

    /// one item of a list of choices
    pub fn pick(r: *Rng, choices: []const []const u8) []const u8 {
        return choices[@intCast(r.rand(@intCast(choices.len)))];
    }
};

// ---- generation ----
const n_cities = 40;
const n_customers = 30000;
const n_products = 3000;
const n_orders = 300000;

pub const Dataset = struct {
    cities: []const u8,
    customers: []const u8,
    products: []const u8,
    orders: []const u8,
};

const regions = [_][]const u8{ "north", "south", "east", "west", "center" };
const tiers = [_][]const u8{ "bronze", "silver", "gold", "platinum" };
const categories = [_][]const u8{ "books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office", "pets", "beauty" };
const statuses = [_][]const u8{ "new", "paid", "shipped", "returned" };

fn cities(a: Allocator, r: *Rng) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(a, "id:int,name:text,region:text,pop:int\n");
    for (1..n_cities + 1) |i| {
        const k = 2 + r.rand(2);
        const name = try r.word(a, k);
        const region = r.pick(&regions);
        const pop = 1000 + r.rand(900000);
        try out.print(a, "{d},{s},{s},{d}\n", .{ i, name, region, pop });
    }
    return out.items;
}

fn customers(a: Allocator, r: *Rng) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(a, "id:int,name:text,city:int,age:int,tier:text\n");
    for (1..n_customers + 1) |i| {
        const first = try r.word(a, 2);
        const last = try r.word(a, 3);
        const city = 1 + r.rand(n_cities);
        const age = 18 + r.rand(60);
        const t = r.pick(&tiers);
        try out.print(a, "{d},{s} {s},{d},{d},{s}\n", .{ i, first, last, city, age, t });
    }
    return out.items;
}

fn products(a: Allocator, r: *Rng) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(a, "id:int,name:text,category:text,price:int,stock:int\n");
    for (1..n_products + 1) |i| {
        const name = try r.word(a, 3);
        const cat = r.pick(&categories);
        const price = 100 + r.rand(50000);
        const stock = r.rand(1000);
        try out.print(a, "{d},{s},{s},{d},{d}\n", .{ i, name, cat, price, stock });
    }
    return out.items;
}

fn orders(a: Allocator, r: *Rng) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(a, "id:int,cust:int,product:int,qty:int,day:int,status:text\n");
    for (1..n_orders + 1) |i| {
        const cust = 1 + r.rand(n_customers);
        const product = 1 + r.rand(n_products);
        const qty = 1 + r.rand(10);
        const day = r.rand(365);
        const status = r.pick(&statuses);
        try out.print(a, "{d},{d},{d},{d},{d},{s}\n", .{ i, cust, product, qty, day, status });
    }
    return out.items;
}

/// all four CSV texts, generated in the fixed order cities, customers, products, orders (made with an arena)
pub fn generate(a: Allocator) !Dataset {
    var r: Rng = .{};
    const c = try cities(a, &r);
    const k = try customers(a, &r);
    const p = try products(a, &r);
    const o = try orders(a, &r);
    return .{ .cities = c, .customers = k, .products = p, .orders = o };
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

/// parses a decimal integer with an optional leading minus sign
pub fn parseLong(s: []const u8) i64 {
    var neg = false;
    var i: usize = 0;
    if (s.len > 0 and s[0] == '-') {
        neg = true;
        i = 1;
    }
    var v: i64 = 0;
    while (i < s.len) : (i += 1) v = v * 10 + (s[i] - '0');
    return if (neg) -v else v;
}

/// Creates a table from CSV text. Empty lines are skipped. Texts are copied into the database.
pub fn load(db: *table.Db, name: []const u8, text: []const u8) !table.Table {
    var t: table.Table = .{ .name = name };
    var lines = std.mem.splitScalar(u8, text, '\n');
    var parts = std.mem.splitScalar(u8, lines.first(), ',');
    while (parts.next()) |part| {
        var nt = std.mem.splitScalar(u8, part, ':');
        const col = nt.first();
        try table.addColumn(db.gpa, &t, try db.strings.allocator().dupe(u8, col), std.mem.eql(u8, nt.rest(), "text"));
    }
    const n = t.cols.items.len;
    const ints = try db.gpa.alloc(i64, n);
    defer db.gpa.free(ints);
    const texts = try db.gpa.alloc([]const u8, n);
    defer db.gpa.free(texts);
    while (lines.next()) |line| {
        if (line.len == 0) continue;
        var fields = std.mem.splitScalar(u8, line, ',');
        for (0..n) |i| {
            const f = fields.next().?;
            if (t.cols.items[i].is_text) texts[i] = f else ints[i] = parseLong(f);
        }
        _ = try table.addRow(db, &t, ints, texts);
    }
    return t;
}
