//! Text output: result tables and the final region report.
const std = @import("std");
const exec = @import("exec.zig");
const table = @import("table.zig");
const Db = table.Db;
const Allocator = std.mem.Allocator;

const max_shown = 20;

fn rtrim(s: []const u8) []const u8 {
    return std.mem.trimEnd(u8, s, " ");
}

/// appends s padded with spaces to w bytes, on the right or the left
fn pad(a: Allocator, out: *std.ArrayList(u8), s: []const u8, w: usize, left: bool) !void {
    if (!left) try out.appendSlice(a, s);
    try out.appendNTimes(a, ' ', w - s.len);
    if (left) try out.appendSlice(a, s);
}

/// text of a cell of the result: column c of stored row r
fn cell(a: Allocator, res: *const exec.Result, c: usize, r: usize) ![]const u8 {
    if (res.is_text.items[c]) return res.texts.items[c].items[r];
    return std.fmt.allocPrint(a, "{d}", .{res.ints.items[c].items[r]});
}

/// The lines printed for the result of a statement.
pub fn formatResult(a: Allocator, res: *const exec.Result) ![]const []const u8 {
    var lines: std.ArrayList([]const u8) = .empty;
    if (res.err.len != 0) {
        try lines.append(a, try std.fmt.allocPrint(a, "error: {s}", .{res.err}));
        return lines.items;
    }
    if (!res.is_table) return res.lines;
    const n = res.order.len;
    const shown = @min(n, max_shown);
    const nc = res.names.items.len;
    const widths = try a.alloc(usize, nc);
    for (widths, 0..) |*w, c| {
        w.* = res.names.items[c].len;
        for (0..shown) |i| w.* = @max(w.*, (try cell(a, res, c, res.order[i])).len);
    }
    var head: std.ArrayList(u8) = .empty;
    var rule: std.ArrayList(u8) = .empty;
    for (0..nc) |c| {
        if (c > 0) {
            try head.appendSlice(a, " | ");
            try rule.appendSlice(a, "-+-");
        }
        try pad(a, &head, res.names.items[c], widths[c], false);
        try rule.appendNTimes(a, '-', widths[c]);
    }
    try lines.append(a, rtrim(head.items));
    try lines.append(a, rule.items);
    for (0..shown) |i| {
        var line: std.ArrayList(u8) = .empty;
        for (0..nc) |c| {
            if (c > 0) try line.appendSlice(a, " | ");
            try pad(a, &line, try cell(a, res, c, res.order[i]), widths[c], !res.is_text.items[c]);
        }
        try lines.append(a, rtrim(line.items));
    }
    if (n > max_shown) try lines.append(a, "...");
    try lines.append(a, try std.fmt.allocPrint(a, "({d} rows)", .{n}));
    return lines.items;
}

/// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
pub fn dollars(a: Allocator, cents: i64) ![]const u8 {
    const sign = if (cents < 0) "-" else "";
    const v = @abs(cents);
    return std.fmt.allocPrint(a, "{s}{d}.{d:0>2}", .{ sign, v / 100, v % 100 });
}

fn tableNamed(db: *const Db, name: []const u8) *const table.Table {
    return &db.tables.items[db.findTable(name).?];
}

/// Customers and revenue per region, computed with the table functions directly.
pub fn regionReport(a: Allocator, db: *const Db) ![]const []const u8 {
    const regions = [_][]const u8{ "north", "south", "east", "west", "center" };
    const cities = tableNamed(db, "cities");
    const customers = tableNamed(db, "customers");
    const products = tableNamed(db, "products");
    const orders = tableNamed(db, "orders");

    // city id -> region number
    var city_region: std.AutoHashMapUnmanaged(i64, usize) = .empty;
    const c_id = table.colIndex(cities, "id").?;
    const c_region = table.colIndex(cities, "region").?;
    for (try table.liveRows(a, cities)) |r| {
        const name = table.getText(cities, r, c_region);
        for (regions, 0..) |region, i| {
            if (std.mem.eql(u8, region, name)) try city_region.put(a, table.getInt(cities, r, c_id), i);
        }
    }

    // customer id -> region number, and customers per region
    var cust_region: std.AutoHashMapUnmanaged(i64, usize) = .empty;
    var counts: [regions.len]i64 = @splat(0);
    const k_id = table.colIndex(customers, "id").?;
    const k_city = table.colIndex(customers, "city").?;
    for (try table.liveRows(a, customers)) |r| {
        if (city_region.get(table.getInt(customers, r, k_city))) |reg| {
            try cust_region.put(a, table.getInt(customers, r, k_id), reg);
            counts[reg] += 1;
        }
    }

    // product id -> price
    var price: std.AutoHashMapUnmanaged(i64, i64) = .empty;
    const p_id = table.colIndex(products, "id").?;
    const p_price = table.colIndex(products, "price").?;
    for (try table.liveRows(a, products)) |r| {
        try price.put(a, table.getInt(products, r, p_id), table.getInt(products, r, p_price));
    }

    var revenue: [regions.len]i64 = @splat(0);
    const o_cust = table.colIndex(orders, "cust").?;
    const o_product = table.colIndex(orders, "product").?;
    const o_qty = table.colIndex(orders, "qty").?;
    const o_status = table.colIndex(orders, "status").?;
    for (try table.liveRows(a, orders)) |r| {
        if (std.mem.eql(u8, table.getText(orders, r, o_status), "returned")) continue;
        const reg = cust_region.get(table.getInt(orders, r, o_cust)) orelse continue;
        const p = price.get(table.getInt(orders, r, o_product)) orelse continue;
        revenue[reg] += p * table.getInt(orders, r, o_qty);
    }

    var lines: std.ArrayList([]const u8) = .empty;
    try lines.append(a, "== report");
    for (regions, 0..) |region, i| {
        try lines.append(a, try std.fmt.allocPrint(a, "{s}: customers={d} revenue={s}", .{ region, counts[i], try dollars(a, revenue[i]) }));
    }
    return lines.items;
}
