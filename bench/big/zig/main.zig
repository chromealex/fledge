//! minidb: a small in-memory database, the "big program" benchmark.
//! Generates four tables as CSV text, loads them, runs a fixed script of statements,
//! two loops of generated queries with checksums, and a report made with the table functions.
//! A port of the Rust version (bench/big/rs); see bench/big/fdg/main.fdg for the choices where the
//! specification is silent.
const std = @import("std");
const data = @import("data.zig");
const exec = @import("exec.zig");
const report = @import("report.zig");
const table = @import("table.zig");
const Db = table.Db;
const Allocator = std.mem.Allocator;

const modulus = 1000000007;

const script = [_][]const u8{
    "SELECT * FROM cities LIMIT 5",
    "select id, name, region, pop from cities where region = 'north' order by pop desc",
    "SELECT id, name, age, tier FROM customers WHERE city = 7 AND age >= 69 ORDER BY age DESC, name",
    "EXPLAIN SELECT id FROM customers WHERE age > 30 AND city = 7",
    "EXPLAIN SELECT id FROM customers WHERE city = 7 OR age > 30",
    "SELECT name, category, price FROM products WHERE (category = 'books' OR category = 'music') AND NOT price < 45000 ORDER BY price DESC LIMIT 8",
    "SELECT id, name, city FROM customers WHERE name CONTAINS 'elo' AND (age < 25 OR age > 72) AND city < 6 ORDER BY id LIMIT 10",
    "Select id, name, tier From customers Where name STARTS 'Ka' And tier != 'gold' And age >= 75 And city > 30 Order By name, id DESC",
    "Select category, COUNT(*) AS n, SUM(stock), MAX(price) - MIN(price) AS spread FROM products GROUP BY category ORDER BY n DESC, category",
    "SELECT status, COUNT(*), SUM(qty), SUM(qty) * 2 AS double_qty, AVG(qty * 100) FROM orders GROUP BY status ORDER BY 1",
    "SELECT customers.age, cities.region, COUNT(*) AS n, SUM(orders.qty * products.price) / 100 AS dollars FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id JOIN products ON orders.product = products.id GROUP BY customers.age, cities.region ORDER BY dollars DESC LIMIT 25",
    "SELECT id, price, stock, price * stock AS value, price / 100 AS dollars, price % 100 AS cents, stock / 0, stock % 0, -price + 1 FROM products WHERE id <= 5",
    "SELECT orders.id, customers.name, orders.qty, orders.day FROM orders JOIN customers ON orders.cust = customers.id WHERE orders.cust = 4242 ORDER BY orders.day DESC",
    "SELECT cities.region, COUNT(*), SUM(orders.qty) AS items FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id GROUP BY cities.region ORDER BY 3 DESC",
    "EXPLAIN SELECT cities.region, COUNT(*), SUM(orders.qty) AS items FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id GROUP BY cities.region ORDER BY 3 DESC",
    "SELECT products.category, SUM(products.price * orders.qty) AS revenue, COUNT(*) FROM orders JOIN products ON orders.product = products.id WHERE orders.status != 'returned' GROUP BY products.category ORDER BY revenue DESC LIMIT 5",
    "SELECT cities.region, customers.age, COUNT(*) AS n, AVG(cities.pop / 1000) FROM customers JOIN cities ON cities.id = customers.city WHERE customers.age > 70 GROUP BY cities.region, customers.age ORDER BY cities.region, n DESC",
    "SELECT cust, COUNT(*) AS n, SUM(qty) AS items, MAX(day) FROM orders GROUP BY cust ORDER BY n DESC, items DESC, cust LIMIT 10",
    "SELECT product, status, COUNT(*), SUM(qty) FROM orders GROUP BY product, status ORDER BY 3 DESC, 1, 2 LIMIT 10",
    "SELECT orders.id, customers.name, products.name, products.price * orders.qty AS amount FROM orders JOIN customers ON orders.cust = customers.id JOIN products ON orders.product = products.id WHERE orders.status = 'paid' ORDER BY amount DESC, orders.id LIMIT 10",
    "SELECT id, cust, qty * day % 97 AS mix FROM orders WHERE NOT status = 'new' AND (day % 3 = 0 OR qty > 8) ORDER BY mix DESC, id LIMIT 5",
    "SELECT orders.id, orders.qty, products.id, products.name FROM orders JOIN products ON products.stock = orders.qty WHERE orders.cust = 4242 ORDER BY 1, 3",
    "EXPLAIN SELECT orders.id, products.id FROM orders JOIN products ON products.stock = orders.qty WHERE orders.cust = 4242",
    "EXPLAIN SELECT * FROM orders WHERE day = 100",
    "CREATE INDEX ON orders (day)",
    "EXPLAIN SELECT * FROM orders WHERE day = 100",
    "SELECT COUNT(*), SUM(qty), MIN(id), MAX(id) FROM orders WHERE day = 100",
    "INSERT INTO customers VALUES (30001, 'Zed Newman', 7, 33, 'gold')",
    "insert into orders values (300002, 30001, 2, -3, 250, 'paid');",
    "SELECT * FROM orders WHERE cust = 30001",
    "UPDATE customers SET city = 8, age = age + 1 WHERE id = 30001",
    "SELECT id, name, city, age FROM customers WHERE city = 8 AND name STARTS 'Zed'",
    "UPDATE orders SET status = 'returned', qty = qty * 2 WHERE cust = 30001 AND day > 200",
    "SELECT id, qty, day, status FROM orders WHERE cust = 30001 ORDER BY id",
    "CREATE INDEX ON customers (tier)",
    "UPDATE customers SET tier = 'diamond' WHERE city = 3 AND age > 75",
    "EXPLAIN SELECT tier, COUNT(*) FROM customers WHERE tier = 'diamond' GROUP BY tier",
    "SELECT tier, COUNT(*), MIN(age), MAX(id) FROM customers WHERE tier = 'diamond' GROUP BY tier",
    "DELETE FROM orders WHERE day = 100 AND qty > 5",
    "SELECT COUNT(*), SUM(qty) FROM orders WHERE day = 100",
    "DELETE FROM customers WHERE id = 30001",
    "SELECT orders.id, customers.name FROM orders JOIN customers ON orders.cust = customers.id WHERE orders.cust = 30001",
    "SELECT COUNT(*), SUM(qty), MIN(qty), MAX(qty), AVG(qty) FROM orders WHERE qty > 100",
    "SELECT name FROM customers WHERE",
    "SELECT id FROM cities LIMIT 3 4",
    "SELECT * FROM users",
    "SELECT orders.x FROM orders",
    "SELECT id FROM orders JOIN customers ON orders.cust = customers.id LIMIT 3",
    "SELECT name + 1 FROM customers LIMIT 1",
    "SELECT id FROM products WHERE price > 10 AND category = 5",
    "SELECT name FROM customers WHERE COUNT(*) > 1",
    "SELECT SUM(MAX(qty)) FROM orders",
    "INSERT INTO cities VALUES (41, 'Nowhere')",
    "CREATE INDEX ON orders (cust)",
};

fn loadDb(gpa: Allocator) !Db {
    var db: Db = .init(gpa);
    // the CSV texts and the words in them are needed only while loading
    var gen: std.heap.ArenaAllocator = .init(gpa);
    defer gen.deinit();
    const d = try data.generate(gen.allocator());
    try db.tables.append(gpa, try data.load(&db, "cities", d.cities));
    try db.tables.append(gpa, try data.load(&db, "customers", d.customers));
    try db.tables.append(gpa, try data.load(&db, "products", d.products));
    try db.tables.append(gpa, try data.load(&db, "orders", d.orders));
    try index(&db, "cities", "id");
    try index(&db, "customers", "id");
    try index(&db, "customers", "city");
    try index(&db, "products", "id");
    try index(&db, "products", "category");
    try index(&db, "orders", "cust");
    try index(&db, "orders", "product");
    return db;
}

fn index(db: *Db, name: []const u8, col: []const u8) !void {
    const t = &db.tables.items[db.findTable(name).?];
    _ = try table.createIndex(db.gpa, t, table.colIndex(t, col).?);
}

/// integer cell of a result: column c of the i-th shown row
fn intAt(r: *const exec.Result, c: usize, i: usize) i64 {
    return r.ints.items[c].items[r.order[i]];
}

fn checksum1(arena: *std.heap.ArenaAllocator, db: *Db) !i64 {
    var sum: i64 = 0;
    for (1..400) |c| {
        defer _ = arena.reset(.retain_capacity);
        const a = arena.allocator();
        const cust = c * 71 % 30000 + 1;
        const src = try std.fmt.allocPrint(a, "SELECT COUNT(*), SUM(qty), MAX(day) FROM orders WHERE cust = {d}", .{cust});
        const r = try exec.execute(a, db, src);
        const v = intAt(&r, 0, 0) + 7 * intAt(&r, 1, 0) + 13 * intAt(&r, 2, 0);
        sum = @rem(sum * 31 + v, modulus);
    }
    return sum;
}

fn checksum2(arena: *std.heap.ArenaAllocator, db: *Db) !i64 {
    var sum: i64 = 0;
    for (1..60) |p| {
        defer _ = arena.reset(.retain_capacity);
        const a = arena.allocator();
        const product = p * 37 % 3000 + 1;
        const src = try std.fmt.allocPrint(a, "SELECT customers.tier, SUM(orders.qty) FROM orders JOIN customers ON " ++
            "orders.cust = customers.id WHERE orders.product = {d} GROUP BY customers.tier ORDER BY 1", .{product});
        const r = try exec.execute(a, db, src);
        for (0..r.rowCount()) |i| {
            const tier = r.texts.items[0].items[r.order[i]];
            sum = @rem(sum * 31 + @as(i64, @intCast(tier.len)) + intAt(&r, 1, i), modulus);
        }
    }
    return sum;
}

pub fn main(init: std.process.Init) !void {
    // the general purpose allocator for release builds; init.gpa checks every allocation in ReleaseSafe
    const gpa = std.heap.smp_allocator;
    var buf: [64 * 1024]u8 = undefined;
    var stdout: std.Io.File.Writer = .init(.stdout(), init.io, &buf);
    const out = &stdout.interface;

    var db = try loadDb(gpa);
    var arena: std.heap.ArenaAllocator = .init(gpa);
    defer arena.deinit();
    for (script, 1..) |stmt, i| {
        defer _ = arena.reset(.retain_capacity);
        const a = arena.allocator();
        try out.print("== Q{d}: {s}\n", .{ i, stmt });
        const r = try exec.execute(a, &db, stmt);
        for (try report.formatResult(a, &r)) |line| try out.print("{s}\n", .{line});
    }
    try out.print("checksum1 {d}\n", .{try checksum1(&arena, &db)});
    try out.print("checksum2 {d}\n", .{try checksum2(&arena, &db)});
    for (try report.regionReport(arena.allocator(), &db)) |line| try out.print("{s}\n", .{line});
    try out.flush();
}
