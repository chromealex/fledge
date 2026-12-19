//! logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
//! and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
//! plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//!
//!   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//!
//! DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
//! Zig has no regex module: the regexes use PCRE2 (Homebrew pcre2, with its JIT; the regex.h of macOS
//! is not safe to call from several threads), SQLite is the system libsqlite3; both declared below.
//! LOGSCOPE_THREADS sets the number of threads (default: all cores).
const std = @import("std");
const Io = std.Io;
const Allocator = std.mem.Allocator;

const gpa = std.heap.smp_allocator;
const session_gap: i64 = 1800;
const chunks: usize = 64;

// ---- C: PCRE2 (Homebrew pcre2) and sqlite3.h ----

const pcre2_code = opaque {};
const pcre2_match_data = opaque {};
const PCRE2_CASELESS = 0x8;
const PCRE2_JIT_COMPLETE = 0x1;
extern fn pcre2_compile_8(pattern: [*]const u8, len: usize, options: u32, err: *c_int, err_offset: *usize, ctx: ?*anyopaque) ?*pcre2_code;
extern fn pcre2_jit_compile_8(code: *pcre2_code, options: u32) c_int;
extern fn pcre2_match_data_create_from_pattern_8(code: *pcre2_code, ctx: ?*anyopaque) ?*pcre2_match_data;
extern fn pcre2_match_8(code: *pcre2_code, s: [*]const u8, len: usize, start: usize, options: u32, md: *pcre2_match_data, ctx: ?*anyopaque) c_int;
extern fn pcre2_get_ovector_pointer_8(md: *pcre2_match_data) [*]usize;
extern fn pcre2_code_free_8(code: *pcre2_code) void;
extern fn pcre2_match_data_free_8(md: *pcre2_match_data) void;

const sqlite3 = opaque {};
const sqlite3_stmt = opaque {};
const SQLITE_OK = 0;
const SQLITE_ROW = 100;
const SQLITE_OPEN_READONLY = 1;
extern fn sqlite3_open_v2(path: [*:0]const u8, db: *?*sqlite3, flags: c_int, vfs: ?[*:0]const u8) c_int;
extern fn sqlite3_prepare_v2(db: *sqlite3, sql: [*:0]const u8, n: c_int, st: *?*sqlite3_stmt, tail: ?*?[*]const u8) c_int;
extern fn sqlite3_step(st: *sqlite3_stmt) c_int;
extern fn sqlite3_column_text(st: *sqlite3_stmt, i: c_int) ?[*]const u8;
extern fn sqlite3_column_bytes(st: *sqlite3_stmt, i: c_int) c_int;
extern fn sqlite3_finalize(st: *sqlite3_stmt) c_int;
extern fn sqlite3_close(db: *sqlite3) c_int;

/// A compiled PCRE2 regex (JIT) with its own match data: one per thread.
const Regex = struct {
    code: *pcre2_code,
    md: *pcre2_match_data,

    fn init(pattern: []const u8, flags: u32) Regex {
        var err: c_int = 0;
        var at: usize = 0;
        const code = pcre2_compile_8(pattern.ptr, pattern.len, flags, &err, &at, null) orelse @panic("bad regex");
        _ = pcre2_jit_compile_8(code, PCRE2_JIT_COMPLETE);
        return .{ .code = code, .md = pcre2_match_data_create_from_pattern_8(code, null) orelse @panic("out of memory") };
    }

    fn deinit(r: *Regex) void {
        pcre2_match_data_free_8(r.md);
        pcre2_code_free_8(r.code);
    }

    /// The first match in s: whole match and groups as slices of s.
    fn find(r: *const Regex, s: []const u8) ?Match {
        if (pcre2_match_8(r.code, s.ptr, s.len, 0, 0, r.md, null) < 0) return null;
        return .{ .s = s, .ov = pcre2_get_ovector_pointer_8(r.md) };
    }

    const Match = struct {
        s: []const u8,
        ov: [*]usize,

        fn group(m: Match, i: usize) []const u8 {
            return m.s[m.ov[2 * i]..m.ov[2 * i + 1]];
        }

        fn start(m: Match) usize {
            return m.ov[0];
        }

        fn end(m: Match) usize {
            return m.ov[1];
        }
    };
};

/// The regexes of the program, one set per thread.
const Regexes = struct {
    id: Regex,
    bot: Regex,
    timeout: Regex,
    login: Regex,
    slow: Regex,

    fn init() Regexes {
        return .{
            .id = .init("/\\d+", 0),
            .bot = .init("bot|crawler|spider", PCRE2_CASELESS),
            .timeout = .init("timeout after (\\d+)ms calling ([\\w.-]+)", 0),
            .login = .init("login failed for user (u\\d+) from (\\d{1,3}(?:\\.\\d{1,3}){3})", PCRE2_CASELESS),
            .slow = .init("slow query \\((\\d+) ms\\): (SELECT|UPDATE|INSERT|DELETE)", 0),
        };
    }

    fn deinit(r: *Regexes) void {
        inline for (.{ &r.id, &r.bot, &r.timeout, &r.login, &r.slow }) |x| x.deinit();
    }
};

// ---- data ----

const Options = struct {
    dir: []const u8 = "",
    since: []const u8 = "",
    until: []const u8 = "",
    top: usize = 10,
    routes: usize = 15,
    bots: bool = false,
    threads: usize = 1,
};

/// One line of access.jsonl; other keys of the line are skipped.
const Access = struct {
    ts: []const u8,
    host: []const u8,
    method: []const u8,
    path: []const u8,
    status: i32,
    latency_ms: f64,
    bytes: i64,
    user: []const u8,
    ua: []const u8,
};

const RouteAcc = struct { requests: i64 = 0, errors: i64 = 0, bytes: i64 = 0, lat: std.ArrayList(i32) = .empty };
const HourAcc = struct { requests: i64 = 0, errors: i64 = 0 };
const UserAcc = struct { requests: i64 = 0, errors: i64 = 0, lat_us: i64 = 0, times: std.ArrayList(i64) = .empty };

/// What one chunk of access lines adds up to.
const AccessPart = struct {
    lines: i64 = 0,
    bad: i64 = 0,
    bots: i64 = 0,
    skipped: i64 = 0,
    routes: std.StringHashMapUnmanaged(RouteAcc) = .empty,
    hours: std.StringHashMapUnmanaged(HourAcc) = .empty,
    status: std.AutoHashMapUnmanaged(i32, i64) = .empty,
    users: std.StringHashMapUnmanaged(UserAcc) = .empty,

    fn add(self: *AccessPart, a: Access, route: []const u8, secs: i64) !void {
        const err = a.status >= 500;
        const us: i32 = @intFromFloat(a.latency_ms * 1000.0 + 0.5);
        const r = try entry(RouteAcc, &self.routes, route);
        r.requests += 1;
        r.bytes += a.bytes;
        try r.lat.append(gpa, us);
        const h = try entry(HourAcc, &self.hours, a.ts[0..13]);
        h.requests += 1;
        const s = try self.status.getOrPutValue(gpa, a.status, 0);
        s.value_ptr.* += 1;
        if (!std.mem.eql(u8, a.user, "-")) {
            const u = try entry(UserAcc, &self.users, a.user);
            u.requests += 1;
            u.lat_us += us;
            try u.times.append(gpa, secs);
            if (err) u.errors += 1;
        }
        if (err) {
            r.errors += 1;
            h.errors += 1;
        }
    }

    fn merge(self: *AccessPart, p: *AccessPart) !void {
        self.lines += p.lines;
        self.bad += p.bad;
        self.bots += p.bots;
        self.skipped += p.skipped;
        var ri = p.routes.iterator();
        while (ri.next()) |e| {
            const t = try entry(RouteAcc, &self.routes, e.key_ptr.*);
            t.requests += e.value_ptr.requests;
            t.errors += e.value_ptr.errors;
            t.bytes += e.value_ptr.bytes;
            try t.lat.appendSlice(gpa, e.value_ptr.lat.items);
            e.value_ptr.lat.deinit(gpa);
        }
        var hi = p.hours.iterator();
        while (hi.next()) |e| {
            const t = try entry(HourAcc, &self.hours, e.key_ptr.*);
            t.requests += e.value_ptr.requests;
            t.errors += e.value_ptr.errors;
        }
        var si = p.status.iterator();
        while (si.next()) |e| (try self.status.getOrPutValue(gpa, e.key_ptr.*, 0)).value_ptr.* += e.value_ptr.*;
        var ui = p.users.iterator();
        while (ui.next()) |e| {
            const t = try entry(UserAcc, &self.users, e.key_ptr.*);
            t.requests += e.value_ptr.requests;
            t.errors += e.value_ptr.errors;
            t.lat_us += e.value_ptr.lat_us;
            try t.times.appendSlice(gpa, e.value_ptr.times.items);
            e.value_ptr.times.deinit(gpa);
        }
        p.routes.deinit(gpa);
        p.hours.deinit(gpa);
        p.status.deinit(gpa);
        p.users.deinit(gpa);
    }
};

/// The value for key, added (with a copy of the key) if missing.
fn entry(comptime V: type, map: *std.StringHashMapUnmanaged(V), key: []const u8) !*V {
    const e = try map.getOrPut(gpa, key);
    if (!e.found_existing) {
        e.key_ptr.* = try gpa.dupe(u8, key);
        e.value_ptr.* = .{};
    }
    return e.value_ptr;
}

const TimeoutAcc = struct { count: i64 = 0, total_ms: i64 = 0, max_ms: i32 = 0 };
const LoginAcc = struct { count: i64 = 0, ips: std.StringHashMapUnmanaged(void) = .empty };
const Ints = struct { list: std.ArrayList(i32) = .empty };

const AppPart = struct {
    lines: i64 = 0,
    bad: i64 = 0,
    /// key: service, a zero byte, level (so the byte order of keys is the order of the pairs)
    levels: std.StringHashMapUnmanaged(i64) = .empty,
    timeouts: std.StringHashMapUnmanaged(TimeoutAcc) = .empty,
    logins: std.StringHashMapUnmanaged(LoginAcc) = .empty,
    slow: std.StringHashMapUnmanaged(Ints) = .empty,

    fn merge(self: *AppPart, p: *AppPart) !void {
        self.lines += p.lines;
        self.bad += p.bad;
        var li = p.levels.iterator();
        while (li.next()) |e| (try self.levels.getOrPutValue(gpa, e.key_ptr.*, 0)).value_ptr.* += e.value_ptr.*;
        var ti = p.timeouts.iterator();
        while (ti.next()) |e| {
            const a = try entry(TimeoutAcc, &self.timeouts, e.key_ptr.*);
            a.count += e.value_ptr.count;
            a.total_ms += e.value_ptr.total_ms;
            a.max_ms = @max(a.max_ms, e.value_ptr.max_ms);
        }
        var gi = p.logins.iterator();
        while (gi.next()) |e| {
            const a = try entry(LoginAcc, &self.logins, e.key_ptr.*);
            a.count += e.value_ptr.count;
            var ii = e.value_ptr.ips.keyIterator();
            while (ii.next()) |ip| try a.ips.put(gpa, ip.*, {});
        }
        var si = p.slow.iterator();
        while (si.next()) |e| try (try entry(Ints, &self.slow, e.key_ptr.*)).list.appendSlice(gpa, e.value_ptr.list.items);
    }
};

const UserInfo = struct { plan: []const u8, country: []const u8 };
const Users = std.StringHashMapUnmanaged(UserInfo);

// ---- report ----

const Summary = struct {
    access_lines: i64,
    bad_access_lines: i64,
    bot_requests: i64,
    filtered_out: i64,
    requests: i64,
    app_lines: i64,
    bad_app_lines: i64,
    users_seen: i64,
    users_in_db: i64,
};
const StatusOut = struct { status: i32, count: i64 };
const RouteOut = struct {
    route: []const u8,
    requests: i64,
    errors: i64,
    error_bp: i64,
    p50_us: i32,
    p90_us: i32,
    p99_us: i32,
    max_us: i32,
    bytes: i64,
};
const HourOut = struct { hour: []const u8, requests: i64, errors: i64 };
const UserOut = struct { user: []const u8, requests: i64, errors: i64, avg_latency_us: i64, plan: []const u8, country: []const u8 };
const PlanOut = struct { plan: []const u8, users: i64 = 0, requests: i64 = 0, errors: i64 = 0, avg_latency_us: i64 = 0 };
const CountryOut = struct { country: []const u8, users: i64 = 0, requests: i64 = 0 };
const SessionOut = struct {
    sessions: i64,
    users: i64,
    requests_per_session_x1000: i64,
    p50_duration_s: i64,
    p90_duration_s: i64,
    max_duration_s: i64,
};
const TimeoutOut = struct { target: []const u8, count: i64, avg_ms: i64, max_ms: i32 };
const LoginOut = struct { user: []const u8, failures: i64, ips: i64 };
const SlowOut = struct { kind: []const u8, count: i64, p50_ms: i32, p95_ms: i32, max_ms: i32 };
const LevelOut = struct { service: []const u8, level: []const u8, count: i64 };
const Report = struct {
    summary: Summary,
    status: []StatusOut,
    routes: []RouteOut,
    hours: []HourOut,
    top_users: []UserOut,
    plans: []PlanOut,
    countries: []CountryOut,
    sessions: SessionOut,
    timeouts: []TimeoutOut,
    failed_logins: []LoginOut,
    slow_queries: []SlowOut,
    levels: []LevelOut,
};

const usage =
    \\usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
    \\
    \\  DIR        folder with access.jsonl, app.csv and users.db
    \\  --since    only requests at or after this time prefix, e.g. 2026-03-14T06
    \\  --until    only requests before this time prefix
    \\  --top      rows in the top lists (10)
    \\  --routes   rows in the route list (15)
    \\  --bots     keep requests of crawlers
;

var fail_text: []const u8 = "";

fn fail(comptime fmt: []const u8, args: anytype) error{Failed} {
    fail_text = std.fmt.allocPrint(gpa, fmt, args) catch "out of memory";
    return error.Failed;
}

fn parseOptions(words: []const [:0]const u8) !Options {
    var o: Options = .{};
    var i: usize = 0;
    while (i < words.len) : (i += 1) {
        const w = words[i];
        const value = struct {
            fn get(ws: []const [:0]const u8, at: *usize, name: []const u8) ![]const u8 {
                at.* += 1;
                if (at.* >= ws.len) return fail("{s} needs a value", .{name});
                return ws[at.*];
            }
        }.get;
        if (eql(w, "-h") or eql(w, "--help")) {
            return error.Help;
        } else if (eql(w, "--since")) {
            o.since = try value(words, &i, w);
        } else if (eql(w, "--until")) {
            o.until = try value(words, &i, w);
        } else if (eql(w, "--top")) {
            o.top = std.fmt.parseInt(usize, try value(words, &i, w), 10) catch return fail("--top takes a number", .{});
        } else if (eql(w, "--routes")) {
            o.routes = std.fmt.parseInt(usize, try value(words, &i, w), 10) catch return fail("--routes takes a number", .{});
        } else if (eql(w, "--bots")) {
            o.bots = true;
        } else if (std.mem.startsWith(u8, w, "-")) {
            return fail("unknown option {s}\n{s}", .{ w, usage });
        } else if (o.dir.len == 0) {
            o.dir = w;
        } else {
            return fail("unexpected argument {s}\n{s}", .{ w, usage });
        }
    }
    if (o.dir.len == 0) return fail("{s}", .{usage});
    return o;
}

fn eql(a: []const u8, b: []const u8) bool {
    return std.mem.eql(u8, a, b);
}

fn less(a: []const u8, b: []const u8) bool {
    return std.mem.order(u8, a, b) == .lt;
}

/// Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant).
fn parseTs(ts: []const u8) !i64 {
    if (ts.len < 19 or ts[4] != '-' or ts[10] != 'T') return error.BadTime;
    const num = struct {
        fn f(s: []const u8, a: usize, z: usize) !i64 {
            return std.fmt.parseInt(i64, s[a..z], 10);
        }
    }.f;
    var y = try num(ts, 0, 4);
    const m = try num(ts, 5, 7);
    const d = try num(ts, 8, 10);
    if (m <= 2) y -= 1;
    const era = @divFloor(y, 400);
    const yoe = y - era * 400;
    const mp = if (m > 2) m - 3 else m + 9;
    const doy = @divTrunc(153 * mp + 2, 5) + d - 1;
    const doe = yoe * 365 + @divTrunc(yoe, 4) - @divTrunc(yoe, 100) + doy;
    const days = era * 146097 + doe - 719468;
    return days * 86400 + try num(ts, 11, 13) * 3600 + try num(ts, 14, 16) * 60 + try num(ts, 17, 19);
}

/// "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id", written into out.
fn routeOf(out: *std.ArrayList(u8), re: *const Regex, method: []const u8, path: []const u8) ![]const u8 {
    out.clearRetainingCapacity();
    try out.appendSlice(gpa, method);
    try out.append(gpa, ' ');
    var rest = path[0 .. std.mem.indexOfScalar(u8, path, '?') orelse path.len];
    while (re.find(rest)) |m| {
        try out.appendSlice(gpa, rest[0..m.start()]);
        try out.appendSlice(gpa, "/:id");
        rest = rest[m.end()..];
    }
    try out.appendSlice(gpa, rest);
    return out.items;
}

/// Nearest rank on a sorted slice.
fn pct(comptime T: type, sorted: []const T, p: usize) T {
    if (sorted.len == 0) return 0;
    return sorted[(sorted.len - 1) * p / 100];
}

fn inRange(ts: []const u8, o: *const Options) bool {
    return !(o.since.len > 0 and less(ts, o.since) or o.until.len > 0 and !less(ts, o.until));
}

/// Calls work(ctx, i) for i in 0..n on o.threads threads.
fn parallel(n: usize, threads: usize, ctx: anytype, comptime work: fn (@TypeOf(ctx), usize) anyerror!void) !void {
    const Ctx = @TypeOf(ctx);
    const Pool = struct {
        next: std.atomic.Value(usize) = .init(0),
        failed: ?anyerror = null,
        fn run(pool: *@This(), c: Ctx, total: usize) void {
            while (true) {
                const i = pool.next.fetchAdd(1, .monotonic);
                if (i >= total) return;
                work(c, i) catch |e| {
                    pool.failed = e;
                };
            }
        }
    };
    var pool: Pool = .{};
    const k = @min(threads, n);
    var handles: std.ArrayList(std.Thread) = .empty;
    defer handles.deinit(gpa);
    for (1..k) |_| try handles.append(gpa, try std.Thread.spawn(.{}, Pool.run, .{ &pool, ctx, n }));
    pool.run(ctx, n);
    for (handles.items) |h| h.join();
    if (pool.failed) |e| return e;
}

fn chunkSize(n: usize) usize {
    return @max((n + chunks - 1) / chunks, 1);
}

/// Some lines of access.jsonl.
fn scanAccess(lines: []const []const u8, o: *const Options, part: *AccessPart) !void {
    var re = Regexes.init();
    defer re.deinit();
    var arena = std.heap.ArenaAllocator.init(gpa);
    defer arena.deinit();
    var route: std.ArrayList(u8) = .empty;
    defer route.deinit(gpa);
    for (lines) |line| {
        if (line.len == 0) continue;
        _ = arena.reset(.retain_capacity);
        part.lines += 1;
        const a = std.json.parseFromSliceLeaky(Access, arena.allocator(), line, .{ .ignore_unknown_fields = true }) catch {
            part.bad += 1;
            continue;
        };
        if (!inRange(a.ts, o)) {
            part.skipped += 1;
            continue;
        }
        if (!o.bots and re.bot.find(a.ua) != null) {
            part.bots += 1;
            continue;
        }
        const secs = parseTs(a.ts) catch {
            part.bad += 1;
            continue;
        };
        try part.add(a, try routeOf(&route, &re.id, a.method, a.path), secs);
    }
}

fn readFile(io: Io, path: []const u8) ![]u8 {
    return Io.Dir.cwd().readFileAlloc(io, path, gpa, .unlimited) catch |e| fail("{s}: {t}", .{ path, e });
}

fn readAccess(io: Io, o: *const Options) !AccessPart {
    const path = try std.fmt.allocPrint(gpa, "{s}/access.jsonl", .{o.dir});
    const text = try readFile(io, path);
    var lines: std.ArrayList([]const u8) = .empty;
    var it = std.mem.splitScalar(u8, text, '\n');
    while (it.next()) |l| try lines.append(gpa, l);
    const size = chunkSize(lines.items.len);
    const n = (lines.items.len + size - 1) / size;
    const parts = try gpa.alloc(AccessPart, n);
    for (parts) |*p| p.* = .{};
    const Ctx = struct { lines: []const []const u8, size: usize, o: *const Options, parts: []AccessPart };
    try parallel(n, o.threads, Ctx{ .lines = lines.items, .size = size, .o = o, .parts = parts }, struct {
        fn work(c: Ctx, i: usize) !void {
            const end = @min((i + 1) * c.size, c.lines.len);
            try scanAccess(c.lines[i * c.size .. end], c.o, &c.parts[i]);
        }
    }.work);
    var all: AccessPart = .{};
    for (parts) |*p| try all.merge(p);
    return all;
}

/// The records of a CSV file after its header line, as the csv crate reads them: quoted fields may hold
/// commas, quotes ("") and line breaks; empty lines are skipped.
fn readCsv(text: []const u8) ![]const []const []const u8 {
    var rows: std.ArrayList([]const []const u8) = .empty;
    var row: std.ArrayList([]const u8) = .empty;
    var field: std.ArrayList(u8) = .empty;
    var i: usize = 0;
    var started = false;
    while (i < text.len) {
        const c = text[i];
        if (c == '"' and field.items.len == 0) {
            i += 1;
            while (i < text.len) : (i += 1) {
                if (text[i] == '"') {
                    if (i + 1 < text.len and text[i + 1] == '"') {
                        try field.append(gpa, '"');
                        i += 1;
                        continue;
                    }
                    i += 1;
                    break;
                }
                try field.append(gpa, text[i]);
            }
            started = true;
            continue;
        }
        switch (c) {
            ',' => {
                try row.append(gpa, try field.toOwnedSlice(gpa));
                started = true;
            },
            '\n' => {
                try row.append(gpa, try field.toOwnedSlice(gpa));
                if (row.items.len > 1 or row.items[0].len > 0) try rows.append(gpa, try row.toOwnedSlice(gpa)) else row.clearRetainingCapacity();
                started = false;
            },
            '\r' => {},
            else => {
                try field.append(gpa, c);
                started = true;
            },
        }
        i += 1;
    }
    if (started) {
        try row.append(gpa, try field.toOwnedSlice(gpa));
        try rows.append(gpa, try row.toOwnedSlice(gpa));
    }
    return if (rows.items.len > 0) rows.items[1..] else rows.items;
}

/// Some rows of app.csv: ts, host, service, level, message.
fn scanApp(rows: []const []const []const u8, o: *const Options, part: *AppPart) !void {
    var re = Regexes.init();
    defer re.deinit();
    var key: std.ArrayList(u8) = .empty;
    defer key.deinit(gpa);
    for (rows) |row| {
        part.lines += 1;
        if (row.len != 5) {
            part.bad += 1;
            continue;
        }
        if (!inRange(row[0], o)) continue;
        key.clearRetainingCapacity();
        try key.print(gpa, "{s}\x00{s}", .{ row[2], row[3] });
        const lv = try part.levels.getOrPut(gpa, key.items);
        if (!lv.found_existing) {
            lv.key_ptr.* = try gpa.dupe(u8, key.items);
            lv.value_ptr.* = 0;
        }
        lv.value_ptr.* += 1;
        const msg = row[4];
        if (std.mem.startsWith(u8, msg, "timeout")) {
            if (re.timeout.find(msg)) |m| {
                const ms = std.fmt.parseInt(i32, m.group(1), 10) catch 0;
                const t = try entry(TimeoutAcc, &part.timeouts, m.group(2));
                t.count += 1;
                t.total_ms += ms;
                t.max_ms = @max(t.max_ms, ms);
            }
        } else if (std.mem.startsWith(u8, msg, "slow")) {
            if (re.slow.find(msg)) |m| {
                const ms = std.fmt.parseInt(i32, m.group(1), 10) catch 0;
                try (try entry(Ints, &part.slow, m.group(2))).list.append(gpa, ms);
            }
        } else if (re.login.find(msg)) |m| {
            const l = try entry(LoginAcc, &part.logins, m.group(1));
            l.count += 1;
            const ip = m.group(2);
            if (!l.ips.contains(ip)) try l.ips.put(gpa, try gpa.dupe(u8, ip), {});
        }
    }
}

fn readApp(io: Io, o: *const Options) !AppPart {
    const path = try std.fmt.allocPrint(gpa, "{s}/app.csv", .{o.dir});
    const rows = try readCsv(try readFile(io, path));
    const size = chunkSize(rows.len);
    const n = (rows.len + size - 1) / size;
    const parts = try gpa.alloc(AppPart, n);
    for (parts) |*p| p.* = .{};
    const Ctx = struct { rows: []const []const []const u8, size: usize, o: *const Options, parts: []AppPart };
    try parallel(n, o.threads, Ctx{ .rows = rows, .size = size, .o = o, .parts = parts }, struct {
        fn work(c: Ctx, i: usize) !void {
            const end = @min((i + 1) * c.size, c.rows.len);
            try scanApp(c.rows[i * c.size .. end], c.o, &c.parts[i]);
        }
    }.work);
    var all: AppPart = .{};
    for (parts) |*p| try all.merge(p);
    return all;
}

fn readUsers(path: [:0]const u8) !Users {
    var db: ?*sqlite3 = null;
    if (sqlite3_open_v2(path, &db, SQLITE_OPEN_READONLY, null) != SQLITE_OK) return fail("{s}: cannot open", .{path});
    defer _ = sqlite3_close(db.?);
    var st: ?*sqlite3_stmt = null;
    if (sqlite3_prepare_v2(db.?, "select id, plan, country from users", -1, &st, null) != SQLITE_OK) return fail("{s}: no users table", .{path});
    defer _ = sqlite3_finalize(st.?);
    const text = struct {
        fn get(s: *sqlite3_stmt, i: c_int) ![]const u8 {
            const p = sqlite3_column_text(s, i) orelse return "";
            return gpa.dupe(u8, p[0..@intCast(sqlite3_column_bytes(s, i))]);
        }
    }.get;
    var users: Users = .empty;
    while (sqlite3_step(st.?) == SQLITE_ROW) {
        try users.put(gpa, try text(st.?, 0), .{ .plan = try text(st.?, 1), .country = try text(st.?, 2) });
    }
    return users;
}

fn routeRows(a: *const AccessPart, limit: usize, threads: usize) ![]RouteOut {
    const out = try gpa.alloc(RouteOut, a.routes.count());
    const accs = try gpa.alloc(*RouteAcc, out.len);
    var it = a.routes.iterator();
    var k: usize = 0;
    while (it.next()) |e| : (k += 1) {
        out[k].route = e.key_ptr.*;
        accs[k] = e.value_ptr;
    }
    const Ctx = struct { out: []RouteOut, accs: []*RouteAcc };
    try parallel(out.len, threads, Ctx{ .out = out, .accs = accs }, struct {
        fn work(c: Ctx, i: usize) !void {
            const r = c.accs[i];
            const lat = try gpa.dupe(i32, r.lat.items);
            defer gpa.free(lat);
            std.mem.sortUnstable(i32, lat, {}, std.sort.asc(i32));
            c.out[i] = .{
                .route = c.out[i].route,
                .requests = r.requests,
                .errors = r.errors,
                .error_bp = @divTrunc(r.errors * 10000, r.requests),
                .p50_us = pct(i32, lat, 50),
                .p90_us = pct(i32, lat, 90),
                .p99_us = pct(i32, lat, 99),
                .max_us = pct(i32, lat, 100),
                .bytes = r.bytes,
            };
        }
    }.work);
    std.mem.sort(RouteOut, out, {}, struct {
        fn lt(_: void, x: RouteOut, y: RouteOut) bool {
            return if (x.requests != y.requests) x.requests > y.requests else less(x.route, y.route);
        }
    }.lt);
    return out[0..@min(limit, out.len)];
}

fn hourRows(a: *const AccessPart) ![]HourOut {
    var out: std.ArrayList(HourOut) = .empty;
    var it = a.hours.iterator();
    while (it.next()) |e| try out.append(gpa, .{ .hour = e.key_ptr.*, .requests = e.value_ptr.requests, .errors = e.value_ptr.errors });
    std.mem.sort(HourOut, out.items, {}, struct {
        fn lt(_: void, x: HourOut, y: HourOut) bool {
            return less(x.hour, y.hour);
        }
    }.lt);
    return out.items;
}

fn statusRows(a: *const AccessPart) ![]StatusOut {
    var out: std.ArrayList(StatusOut) = .empty;
    var it = a.status.iterator();
    while (it.next()) |e| try out.append(gpa, .{ .status = e.key_ptr.*, .count = e.value_ptr.* });
    std.mem.sort(StatusOut, out.items, {}, struct {
        fn lt(_: void, x: StatusOut, y: StatusOut) bool {
            return x.status < y.status;
        }
    }.lt);
    return out.items;
}

fn infoOf(users: *const Users, id: []const u8) UserInfo {
    return users.get(id) orelse .{ .plan = "unknown", .country = "unknown" };
}

fn userRows(a: *const AccessPart, users: *const Users, limit: usize) ![]UserOut {
    const Id = struct { id: []const u8, u: *const UserAcc };
    var ids: std.ArrayList(Id) = .empty;
    var it = a.users.iterator();
    while (it.next()) |e| try ids.append(gpa, .{ .id = e.key_ptr.*, .u = e.value_ptr });
    std.mem.sort(Id, ids.items, {}, struct {
        fn lt(_: void, x: Id, y: Id) bool {
            return if (x.u.requests != y.u.requests) x.u.requests > y.u.requests else less(x.id, y.id);
        }
    }.lt);
    const out = try gpa.alloc(UserOut, @min(limit, ids.items.len));
    for (out, ids.items[0..out.len]) |*o, x| {
        const info = infoOf(users, x.id);
        o.* = .{
            .user = x.id,
            .requests = x.u.requests,
            .errors = x.u.errors,
            .avg_latency_us = @divTrunc(x.u.lat_us, x.u.requests),
            .plan = info.plan,
            .country = info.country,
        };
    }
    return out;
}

fn planRows(a: *const AccessPart, users: *const Users) ![]PlanOut {
    const Acc = struct { p: PlanOut, lat: i64 };
    var plans: std.StringHashMapUnmanaged(Acc) = .empty;
    var it = a.users.iterator();
    while (it.next()) |e| {
        const plan = infoOf(users, e.key_ptr.*).plan;
        const g = try plans.getOrPut(gpa, plan);
        if (!g.found_existing) g.value_ptr.* = .{ .p = .{ .plan = plan }, .lat = 0 };
        g.value_ptr.p.users += 1;
        g.value_ptr.p.requests += e.value_ptr.requests;
        g.value_ptr.p.errors += e.value_ptr.errors;
        g.value_ptr.lat += e.value_ptr.lat_us;
    }
    var out: std.ArrayList(PlanOut) = .empty;
    var pi = plans.valueIterator();
    while (pi.next()) |v| {
        var p = v.p;
        p.avg_latency_us = @divTrunc(v.lat, p.requests);
        try out.append(gpa, p);
    }
    std.mem.sort(PlanOut, out.items, {}, struct {
        fn lt(_: void, x: PlanOut, y: PlanOut) bool {
            return less(x.plan, y.plan);
        }
    }.lt);
    return out.items;
}

fn countryRows(a: *const AccessPart, users: *const Users, limit: usize) ![]CountryOut {
    var by: std.StringHashMapUnmanaged(CountryOut) = .empty;
    var it = a.users.iterator();
    while (it.next()) |e| {
        const c = infoOf(users, e.key_ptr.*).country;
        const g = try by.getOrPut(gpa, c);
        if (!g.found_existing) g.value_ptr.* = .{ .country = c };
        g.value_ptr.users += 1;
        g.value_ptr.requests += e.value_ptr.requests;
    }
    var out: std.ArrayList(CountryOut) = .empty;
    var vi = by.valueIterator();
    while (vi.next()) |v| try out.append(gpa, v.*);
    std.mem.sort(CountryOut, out.items, {}, struct {
        fn lt(_: void, x: CountryOut, y: CountryOut) bool {
            return if (x.requests != y.requests) x.requests > y.requests else less(x.country, y.country);
        }
    }.lt);
    return out.items[0..@min(limit, out.items.len)];
}

/// A session ends after session_gap seconds without a request.
fn sessionRows(a: *const AccessPart, threads: usize) !SessionOut {
    const accs = try gpa.alloc(*const UserAcc, a.users.count());
    var it = a.users.valueIterator();
    var k: usize = 0;
    var requests: i64 = 0;
    while (it.next()) |u| : (k += 1) {
        accs[k] = u;
        requests += u.requests;
    }
    const size = chunkSize(accs.len);
    const n = (accs.len + size - 1) / size;
    const durs = try gpa.alloc(std.ArrayList(i64), n);
    for (durs) |*d| d.* = .empty;
    const Ctx = struct { accs: []*const UserAcc, size: usize, durs: []std.ArrayList(i64) };
    try parallel(n, threads, Ctx{ .accs = accs, .size = size, .durs = durs }, struct {
        fn work(c: Ctx, i: usize) !void {
            for (c.accs[i * c.size .. @min((i + 1) * c.size, c.accs.len)]) |u| {
                const t = try gpa.dupe(i64, u.times.items);
                defer gpa.free(t);
                std.mem.sortUnstable(i64, t, {}, std.sort.asc(i64));
                var start = t[0];
                for (t[0 .. t.len - 1], t[1..]) |x, y| {
                    if (y - x > session_gap) {
                        try c.durs[i].append(gpa, x - start);
                        start = y;
                    }
                }
                try c.durs[i].append(gpa, t[t.len - 1] - start);
            }
        }
    }.work);
    var all: std.ArrayList(i64) = .empty;
    for (durs) |d| try all.appendSlice(gpa, d.items);
    std.mem.sortUnstable(i64, all.items, {}, std.sort.asc(i64));
    const count: i64 = @intCast(all.items.len);
    return .{
        .sessions = count,
        .users = @intCast(a.users.count()),
        .requests_per_session_x1000 = @divTrunc(requests * 1000, @max(count, 1)),
        .p50_duration_s = pct(i64, all.items, 50),
        .p90_duration_s = pct(i64, all.items, 90),
        .max_duration_s = pct(i64, all.items, 100),
    };
}

fn timeoutRows(p: *const AppPart) ![]TimeoutOut {
    var out: std.ArrayList(TimeoutOut) = .empty;
    var it = p.timeouts.iterator();
    while (it.next()) |e| {
        const t = e.value_ptr;
        try out.append(gpa, .{ .target = e.key_ptr.*, .count = t.count, .avg_ms = @divTrunc(t.total_ms, t.count), .max_ms = t.max_ms });
    }
    std.mem.sort(TimeoutOut, out.items, {}, struct {
        fn lt(_: void, x: TimeoutOut, y: TimeoutOut) bool {
            return if (x.count != y.count) x.count > y.count else less(x.target, y.target);
        }
    }.lt);
    return out.items;
}

fn loginRows(p: *const AppPart, limit: usize) ![]LoginOut {
    var out: std.ArrayList(LoginOut) = .empty;
    var it = p.logins.iterator();
    while (it.next()) |e| try out.append(gpa, .{ .user = e.key_ptr.*, .failures = e.value_ptr.count, .ips = e.value_ptr.ips.count() });
    std.mem.sort(LoginOut, out.items, {}, struct {
        fn lt(_: void, x: LoginOut, y: LoginOut) bool {
            return if (x.failures != y.failures) x.failures > y.failures else less(x.user, y.user);
        }
    }.lt);
    return out.items[0..@min(limit, out.items.len)];
}

fn slowRows(p: *const AppPart) ![]SlowOut {
    var out: std.ArrayList(SlowOut) = .empty;
    var it = p.slow.iterator();
    while (it.next()) |e| {
        const ms = e.value_ptr.list.items;
        std.mem.sortUnstable(i32, ms, {}, std.sort.asc(i32));
        try out.append(gpa, .{ .kind = e.key_ptr.*, .count = @intCast(ms.len), .p50_ms = pct(i32, ms, 50), .p95_ms = pct(i32, ms, 95), .max_ms = pct(i32, ms, 100) });
    }
    std.mem.sort(SlowOut, out.items, {}, struct {
        fn lt(_: void, x: SlowOut, y: SlowOut) bool {
            return less(x.kind, y.kind);
        }
    }.lt);
    return out.items;
}

fn levelRows(p: *const AppPart) ![]LevelOut {
    var keys: std.ArrayList([]const u8) = .empty;
    var it = p.levels.keyIterator();
    while (it.next()) |k| try keys.append(gpa, k.*);
    std.mem.sort([]const u8, keys.items, {}, struct {
        fn lt(_: void, x: []const u8, y: []const u8) bool {
            return less(x, y);
        }
    }.lt);
    const out = try gpa.alloc(LevelOut, keys.items.len);
    for (out, keys.items) |*o, k| {
        const z = std.mem.indexOfScalar(u8, k, 0).?;
        o.* = .{ .service = k[0..z], .level = k[z + 1 ..], .count = p.levels.get(k).? };
    }
    return out;
}

fn report(io: Io, o: *const Options) !Report {
    const a = try readAccess(io, o);
    const app = try readApp(io, o);
    const users = try readUsers(try std.fmt.allocPrintSentinel(gpa, "{s}/users.db", .{o.dir}, 0));
    var requests: i64 = 0;
    var ri = a.routes.valueIterator();
    while (ri.next()) |r| requests += r.requests;
    var in_db: i64 = 0;
    var ui = a.users.keyIterator();
    while (ui.next()) |id| {
        if (users.contains(id.*)) in_db += 1;
    }
    return .{
        .summary = .{
            .access_lines = a.lines,
            .bad_access_lines = a.bad,
            .bot_requests = a.bots,
            .filtered_out = a.skipped,
            .requests = requests,
            .app_lines = app.lines,
            .bad_app_lines = app.bad,
            .users_seen = @intCast(a.users.count()),
            .users_in_db = in_db,
        },
        .status = try statusRows(&a),
        .routes = try routeRows(&a, o.routes, o.threads),
        .hours = try hourRows(&a),
        .top_users = try userRows(&a, &users, o.top),
        .plans = try planRows(&a, &users),
        .countries = try countryRows(&a, &users, o.top),
        .sessions = try sessionRows(&a, o.threads),
        .timeouts = try timeoutRows(&app),
        .failed_logins = try loginRows(&app, o.top),
        .slow_queries = try slowRows(&app),
        .levels = try levelRows(&app),
    };
}

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    var buf: [1 << 16]u8 = undefined;
    var stdout: Io.File.Writer = .init(.stdout(), io, &buf);
    const w = &stdout.interface;
    var o = parseOptions(args[1..]) catch |e| switch (e) {
        error.Help => {
            try w.print("{s}\n", .{usage});
            try w.flush();
            return;
        },
        error.Failed => {
            std.debug.print("Error: {s}\n", .{fail_text});
            std.process.exit(1);
        },
    };
    o.threads = if (init.environ_map.get("LOGSCOPE_THREADS")) |t| try std.fmt.parseInt(usize, t, 10) else try std.Thread.getCpuCount();
    const r = report(io, &o) catch |e| switch (e) {
        error.Failed => {
            std.debug.print("Error: {s}\n", .{fail_text});
            std.process.exit(1);
        },
        else => return e,
    };
    try std.json.Stringify.value(r, .{ .whitespace = .indent_2 }, w);
    try w.writeByte('\n');
    try w.flush();
}

test "times" {
    try std.testing.expectEqual(@as(i64, 0), try parseTs("1970-01-01T00:00:00Z"));
    try std.testing.expectEqual(@as(i64, 1773446400), try parseTs("2026-03-14T00:00:00Z"));
    try std.testing.expectEqual(@as(i64, 1709251199), try parseTs("2024-02-29T23:59:59Z"));
    try std.testing.expectError(error.BadTime, parseTs("garbage"));
}

test "percentiles" {
    try std.testing.expectEqual(@as(i32, 0), pct(i32, &.{}, 50));
    try std.testing.expectEqual(@as(i32, 5), pct(i32, &.{5}, 99));
    try std.testing.expectEqual(@as(i32, 5), pct(i32, &.{ 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 }, 50));
    try std.testing.expectEqual(@as(i32, 10), pct(i32, &.{ 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 }, 100));
}
