// logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
// and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
// plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//
//   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//
// DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
// LOGSCOPE_THREADS=1 runs everything on one thread.
import Foundation
import SQLite3

let reID = #/\/\d+/#
let reBot = #/bot|crawler|spider/#.ignoresCase()
let reTimeout = #/timeout after (\d+)ms calling ([\w.-]+)/#
let reLogin = #/login failed for user (u\d+) from (\d{1,3}(?:\.\d{1,3}){3})/#.ignoresCase()
let reSlow = #/slow query \((\d+) ms\): (SELECT|UPDATE|INSERT|DELETE)/#
let sessionGap: Int64 = 1800
let chunks = 64
let oneThread = ProcessInfo.processInfo.environment["LOGSCOPE_THREADS"] == "1"

struct Failure: Error, CustomStringConvertible {
    let description: String
}

struct Options {
    var dir = ""
    var since = ""
    var until = ""
    var top = 10
    var routes = 15
    var bots = false
}

/// One line of access.jsonl; other keys of the line are skipped.
struct Access: Decodable {
    let ts: String
    let host: String
    let method: String
    let path: String
    let status: Int32
    let latencyMs: Double
    let bytes: Int64
    let user: String
    let ua: String
}

struct RouteAcc {
    var requests: Int64 = 0
    var errors: Int64 = 0
    var bytes: Int64 = 0
    var lat: [Int32] = []
}

struct HourAcc {
    var requests: Int64 = 0
    var errors: Int64 = 0
}

struct UserAcc {
    var requests: Int64 = 0
    var errors: Int64 = 0
    var latUs: Int64 = 0
    var times: [Int64] = []
}

/// What one chunk of access lines adds up to.
struct AccessPart {
    var lines: Int64 = 0
    var bad: Int64 = 0
    var bots: Int64 = 0
    var skipped: Int64 = 0
    var routes: [String: RouteAcc] = [:]
    var hours: [String: HourAcc] = [:]
    var status: [Int32: Int64] = [:]
    var users: [String: UserAcc] = [:]

    mutating func add(_ a: Access, _ secs: Int64) {
        let err = a.status >= 500
        let us = Int32(a.latencyMs * 1000.0 + 0.5)
        let route = routeOf(a.method, a.path)
        routes[route, default: RouteAcc()].requests += 1
        routes[route]!.bytes += a.bytes
        routes[route]!.lat.append(us)
        let hour = String(a.ts.prefix(13))
        hours[hour, default: HourAcc()].requests += 1
        status[a.status, default: 0] += 1
        if a.user != "-" {
            users[a.user, default: UserAcc()].requests += 1
            users[a.user]!.latUs += Int64(us)
            users[a.user]!.times.append(secs)
            if err {
                users[a.user]!.errors += 1
            }
        }
        if err {
            routes[route]!.errors += 1
            hours[hour]!.errors += 1
        }
    }

    mutating func merge(_ p: AccessPart) {
        lines += p.lines
        bad += p.bad
        bots += p.bots
        skipped += p.skipped
        for (k, r) in p.routes {
            routes[k, default: RouteAcc()].requests += r.requests
            routes[k]!.errors += r.errors
            routes[k]!.bytes += r.bytes
            routes[k]!.lat += r.lat
        }
        for (k, h) in p.hours {
            hours[k, default: HourAcc()].requests += h.requests
            hours[k]!.errors += h.errors
        }
        for (k, n) in p.status {
            status[k, default: 0] += n
        }
        for (k, u) in p.users {
            users[k, default: UserAcc()].requests += u.requests
            users[k]!.errors += u.errors
            users[k]!.latUs += u.latUs
            users[k]!.times += u.times
        }
    }
}

struct TimeoutAcc {
    var count: Int64 = 0
    var totalMs: Int64 = 0
    var maxMs: Int32 = 0
}

struct LoginAcc {
    var count: Int64 = 0
    var ips: Set<String> = []
}

struct LevelKey: Hashable {
    let service: String
    let level: String
}

struct AppPart {
    var lines: Int64 = 0
    var bad: Int64 = 0
    var levels: [LevelKey: Int64] = [:]
    var timeouts: [String: TimeoutAcc] = [:]
    var logins: [String: LoginAcc] = [:]
    var slow: [String: [Int32]] = [:]

    mutating func merge(_ p: AppPart) {
        lines += p.lines
        bad += p.bad
        for (k, n) in p.levels {
            levels[k, default: 0] += n
        }
        for (k, t) in p.timeouts {
            timeouts[k, default: TimeoutAcc()].count += t.count
            timeouts[k]!.totalMs += t.totalMs
            timeouts[k]!.maxMs = max(timeouts[k]!.maxMs, t.maxMs)
        }
        for (k, l) in p.logins {
            logins[k, default: LoginAcc()].count += l.count
            logins[k]!.ips.formUnion(l.ips)
        }
        for (k, v) in p.slow {
            slow[k, default: []] += v
        }
    }
}

struct UserInfo {
    let plan: String
    let country: String
}

struct Summary {
    let accessLines, badAccessLines, botRequests, filteredOut, requests: Int64
    let appLines, badAppLines, usersSeen, usersInDb: Int64
}

struct StatusOut {
    let status: Int32
    let count: Int64
}

struct RouteOut {
    let route: String
    let requests, errors, errorBp: Int64
    let p50Us, p90Us, p99Us, maxUs: Int32
    let bytes: Int64
}

struct HourOut {
    let hour: String
    let requests, errors: Int64
}

struct UserOut {
    let user: String
    let requests, errors, avgLatencyUs: Int64
    let plan, country: String
}

struct PlanOut {
    let plan: String
    var users: Int64 = 0, requests: Int64 = 0, errors: Int64 = 0, avgLatencyUs: Int64 = 0
}

struct CountryOut {
    let country: String
    var users: Int64 = 0, requests: Int64 = 0
}

struct SessionOut {
    let sessions, users, requestsPerSessionX1000, p50DurationS, p90DurationS, maxDurationS: Int64
}

struct TimeoutOut {
    let target: String
    let count, avgMs: Int64
    let maxMs: Int32
}

struct LoginOut {
    let user: String
    let failures, ips: Int64
}

struct SlowOut {
    let kind: String
    let count: Int64
    let p50Ms, p95Ms, maxMs: Int32
}

struct LevelOut {
    let service, level: String
    let count: Int64
}

struct Report {
    let summary: Summary
    let status: [StatusOut]
    let routes: [RouteOut]
    let hours: [HourOut]
    let topUsers: [UserOut]
    let plans: [PlanOut]
    let countries: [CountryOut]
    let sessions: SessionOut
    let timeouts: [TimeoutOut]
    let failedLogins: [LoginOut]
    let slowQueries: [SlowOut]
    let levels: [LevelOut]
}

let usage = """
    usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

      DIR        folder with access.jsonl, app.csv and users.db
      --since    only requests at or after this time prefix, e.g. 2026-03-14T06
      --until    only requests before this time prefix
      --top      rows in the top lists (10)
      --routes   rows in the route list (15)
      --bots     keep requests of crawlers
    """

func parseOptions(_ words: [String]) throws -> Options {
    var o = Options()
    var it = words.makeIterator()
    func value(_ name: String) throws -> String {
        guard let v = it.next() else { throw Failure(description: "\(name) needs a value") }
        return v
    }
    while let w = it.next() {
        switch w {
        case "-h", "--help":
            print(usage)
            exit(0)
        case "--since": o.since = try value("--since")
        case "--until": o.until = try value("--until")
        case "--top":
            guard let n = Int(try value("--top")) else { throw Failure(description: "--top takes a number") }
            o.top = n
        case "--routes":
            guard let n = Int(try value("--routes")) else { throw Failure(description: "--routes takes a number") }
            o.routes = n
        case "--bots": o.bots = true
        case let s where s.hasPrefix("-"): throw Failure(description: "unknown option \(s)\n\(usage)")
        case let s where o.dir.isEmpty: o.dir = s
        default: throw Failure(description: "unexpected argument \(w)\n\(usage)")
        }
    }
    if o.dir.isEmpty {
        throw Failure(description: usage)
    }
    return o
}

/// Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant).
func parseTs(_ ts: String) throws -> Int64 {
    let b = Array(ts.utf8)
    if b.count < 19 || b[4] != UInt8(ascii: "-") || b[10] != UInt8(ascii: "T") {
        throw Failure(description: "bad time: \(ts)")
    }
    func num(_ a: Int, _ z: Int) throws -> Int64 {
        guard let s = String(bytes: b[a..<z], encoding: .utf8), let n = Int64(s) else {
            throw Failure(description: "bad time: \(ts)")
        }
        return n
    }
    var y = try num(0, 4)
    let m = try num(5, 7), d = try num(8, 10)
    if m <= 2 {
        y -= 1
    }
    let era = (y >= 0 ? y : y - 399) / 400
    let yoe = y - era * 400
    let mp = m > 2 ? m - 3 : m + 9
    let doy = (153 * mp + 2) / 5 + d - 1
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    let days = era * 146097 + doe - 719468
    return try days * 86400 + num(11, 13) * 3600 + num(14, 16) * 60 + num(17, 19)
}

/// "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id".
func routeOf(_ method: String, _ path: String) -> String {
    let base = path.split(separator: "?", maxSplits: 1, omittingEmptySubsequences: false)[0]
    return method + " " + base.replacing(reID, with: "/:id")
}

/// Nearest rank on a sorted array.
func pct<T: BinaryInteger>(_ sorted: [T], _ p: Int) -> T {
    sorted.isEmpty ? 0 : sorted[(sorted.count - 1) * p / 100]
}

func inRange(_ ts: String, _ o: Options) -> Bool {
    !(!o.since.isEmpty && ts < o.since || !o.until.isEmpty && ts >= o.until)
}

/// Runs f for 0..<n on all cores (or one after the other with LOGSCOPE_THREADS=1).
func parallelMap<T>(_ n: Int, _ f: (Int) -> T) -> [T] {
    if oneThread {
        return (0..<n).map(f)
    }
    var out = [T?](repeating: nil, count: n)
    out.withUnsafeMutableBufferPointer { buf in
        DispatchQueue.concurrentPerform(iterations: n) { i in buf[i] = f(i) }
    }
    return out.map { $0! }
}

/// Some lines of access.jsonl.
func scanAccess(_ text: Data, _ lines: ArraySlice<Range<Int>>, _ o: Options) -> AccessPart {
    var part = AccessPart()
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    for r in lines where !r.isEmpty {
        part.lines += 1
        guard let a = try? decoder.decode(Access.self, from: text[r]) else {
            part.bad += 1
            continue
        }
        if !inRange(a.ts, o) {
            part.skipped += 1
            continue
        }
        if !o.bots && a.ua.contains(reBot) {
            part.bots += 1
            continue
        }
        if let secs = try? parseTs(a.ts) {
            part.add(a, secs)
        } else {
            part.bad += 1
        }
    }
    return part
}

func chunked<T>(_ items: [T]) -> [ArraySlice<T>] {
    let size = max((items.count + chunks - 1) / chunks, 1)
    return stride(from: 0, to: items.count, by: size).map { items[$0..<min($0 + size, items.count)] }
}

func readFile(_ path: String) throws -> Data {
    do {
        return try Data(contentsOf: URL(fileURLWithPath: path))
    } catch {
        throw Failure(description: "\(path): \(error.localizedDescription)")
    }
}

func readAccess(_ o: Options) throws -> AccessPart {
    let text = try readFile("\(o.dir)/access.jsonl")
    var lines: [Range<Int>] = []
    var start = text.startIndex
    text.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        for (i, c) in buf.enumerated() where c == 10 {
            lines.append(start..<i)
            start = i + 1
        }
    }
    lines.append(start..<text.endIndex)
    let parts = chunked(lines)
    var all = AccessPart()
    for p in parallelMap(parts.count, { scanAccess(text, parts[$0], o) }) {
        all.merge(p)
    }
    return all
}

/// The records of a CSV file with a header line, as the csv crate reads them: quoted fields may hold
/// commas, quotes ("") and line breaks; empty lines are skipped.
func readCSV(_ path: String) throws -> [[String]] {
    let data = try readFile(path)
    var rows: [[String]] = []
    data.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        let n = buf.count
        var i = 0
        var row: [String] = []
        var field: [UInt8] = []
        func endField() {
            row.append(String(decoding: field, as: UTF8.self))
            field.removeAll(keepingCapacity: true)
        }
        func endRow() {
            endField()
            if !(row.count == 1 && row[0].isEmpty) {
                rows.append(row)
            }
            row = []
        }
        while i < n {
            var c = buf[i]
            if c == UInt8(ascii: "\"") && field.isEmpty {
                i += 1
                while i < n {
                    c = buf[i]
                    if c == UInt8(ascii: "\"") {
                        if i + 1 < n && buf[i + 1] == UInt8(ascii: "\"") {
                            field.append(c)
                            i += 2
                            continue
                        }
                        i += 1
                        break
                    }
                    field.append(c)
                    i += 1
                }
                continue
            }
            switch c {
            case UInt8(ascii: ","): endField()
            case UInt8(ascii: "\n"): endRow()
            case UInt8(ascii: "\r"): break
            default: field.append(c)
            }
            i += 1
        }
        if !field.isEmpty || !row.isEmpty {
            endRow()
        }
    }
    return Array(rows.dropFirst())
}

/// Some rows of app.csv: ts, host, service, level, message.
func scanApp(_ rows: ArraySlice<[String]>, _ o: Options) -> AppPart {
    var part = AppPart()
    for row in rows {
        part.lines += 1
        if row.count != 5 {
            part.bad += 1
            continue
        }
        if !inRange(row[0], o) {
            continue
        }
        part.levels[LevelKey(service: row[2], level: row[3]), default: 0] += 1
        let msg = row[4]
        if msg.hasPrefix("timeout") {
            if let c = msg.firstMatch(of: reTimeout) {
                let ms = Int32(c.1) ?? 0
                let target = String(c.2)
                part.timeouts[target, default: TimeoutAcc()].count += 1
                part.timeouts[target]!.totalMs += Int64(ms)
                part.timeouts[target]!.maxMs = max(part.timeouts[target]!.maxMs, ms)
            }
        } else if msg.hasPrefix("slow") {
            if let c = msg.firstMatch(of: reSlow) {
                part.slow[String(c.2), default: []].append(Int32(c.1) ?? 0)
            }
        } else if let c = msg.firstMatch(of: reLogin) {
            let user = String(c.1)
            part.logins[user, default: LoginAcc()].count += 1
            part.logins[user]!.ips.insert(String(c.2))
        }
    }
    return part
}

func readApp(_ o: Options) throws -> AppPart {
    let rows = try readCSV("\(o.dir)/app.csv")
    let parts = chunked(rows)
    var all = AppPart()
    for p in parallelMap(parts.count, { scanApp(parts[$0], o) }) {
        all.merge(p)
    }
    return all
}

func readUsers(_ path: String) throws -> [String: UserInfo] {
    var db: OpaquePointer?
    guard sqlite3_open_v2(path, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else {
        throw Failure(description: "\(path): \(String(cString: sqlite3_errmsg(db)))")
    }
    defer { sqlite3_close(db) }
    var st: OpaquePointer?
    guard sqlite3_prepare_v2(db, "select id, plan, country from users", -1, &st, nil) == SQLITE_OK else {
        throw Failure(description: String(cString: sqlite3_errmsg(db)))
    }
    defer { sqlite3_finalize(st) }
    var users: [String: UserInfo] = [:]
    while sqlite3_step(st) == SQLITE_ROW {
        let text = { (i: Int32) in String(cString: sqlite3_column_text(st, i)) }
        users[text(0)] = UserInfo(plan: text(1), country: text(2))
    }
    return users
}

func routeRows(_ a: AccessPart, _ limit: Int) -> [RouteOut] {
    let routes = Array(a.routes)
    var out = parallelMap(routes.count) { i -> RouteOut in
        let (name, r) = routes[i]
        let lat = r.lat.sorted()
        return RouteOut(route: name, requests: r.requests, errors: r.errors, errorBp: r.errors * 10000 / r.requests,
                        p50Us: pct(lat, 50), p90Us: pct(lat, 90), p99Us: pct(lat, 99), maxUs: pct(lat, 100), bytes: r.bytes)
    }
    out.sort { ($0.requests, $1.route) > ($1.requests, $0.route) }
    return Array(out.prefix(limit))
}

func hourRows(_ a: AccessPart) -> [HourOut] {
    a.hours.map { HourOut(hour: $0.key, requests: $0.value.requests, errors: $0.value.errors) }.sorted { $0.hour < $1.hour }
}

func statusRows(_ a: AccessPart) -> [StatusOut] {
    a.status.map { StatusOut(status: $0.key, count: $0.value) }.sorted { $0.status < $1.status }
}

func infoOf(_ users: [String: UserInfo], _ id: String) -> (plan: String, country: String) {
    guard let u = users[id] else { return ("unknown", "unknown") }
    return (u.plan, u.country)
}

func userRows(_ a: AccessPart, _ users: [String: UserInfo], _ limit: Int) -> [UserOut] {
    let ids = a.users.sorted { ($0.value.requests, $1.key) > ($1.value.requests, $0.key) }
    return ids.prefix(limit).map { id, u in
        let info = infoOf(users, id)
        return UserOut(user: id, requests: u.requests, errors: u.errors, avgLatencyUs: u.latUs / u.requests,
                       plan: info.plan, country: info.country)
    }
}

func planRows(_ a: AccessPart, _ users: [String: UserInfo]) -> [PlanOut] {
    var plans: [String: (PlanOut, Int64)] = [:]
    for (id, u) in a.users {
        let plan = infoOf(users, id).plan
        plans[plan, default: (PlanOut(plan: plan), 0)].0.users += 1
        plans[plan]!.0.requests += u.requests
        plans[plan]!.0.errors += u.errors
        plans[plan]!.1 += u.latUs
    }
    return plans.keys.sorted().map { k in
        var (p, lat) = plans[k]!
        p.avgLatencyUs = lat / p.requests
        return p
    }
}

func countryRows(_ a: AccessPart, _ users: [String: UserInfo], _ limit: Int) -> [CountryOut] {
    var by: [String: CountryOut] = [:]
    for (id, u) in a.users {
        let c = infoOf(users, id).country
        by[c, default: CountryOut(country: c)].users += 1
        by[c]!.requests += u.requests
    }
    let out = by.values.sorted { ($0.requests, $1.country) > ($1.requests, $0.country) }
    return Array(out.prefix(limit))
}

/// A session ends after sessionGap seconds without a request.
func sessionRows(_ a: AccessPart) -> SessionOut {
    let users = Array(a.users.values)
    let parts = chunked(users)
    var all = parallelMap(parts.count) { i -> [Int64] in
        var durs: [Int64] = []
        for u in parts[i] {
            let t = u.times.sorted()
            var start = t[0]
            for j in 1..<t.count where t[j] - t[j - 1] > sessionGap {
                durs.append(t[j - 1] - start)
                start = t[j]
            }
            durs.append(t[t.count - 1] - start)
        }
        return durs
    }.flatMap { $0 }
    all.sort()
    let requests = a.users.values.reduce(0) { $0 + $1.requests }
    let n = Int64(all.count)
    return SessionOut(sessions: n, users: Int64(a.users.count), requestsPerSessionX1000: requests * 1000 / max(n, 1),
                      p50DurationS: pct(all, 50), p90DurationS: pct(all, 90), maxDurationS: pct(all, 100))
}

func timeoutRows(_ p: AppPart) -> [TimeoutOut] {
    p.timeouts.map { TimeoutOut(target: $0.key, count: $0.value.count, avgMs: $0.value.totalMs / $0.value.count, maxMs: $0.value.maxMs) }
        .sorted { ($0.count, $1.target) > ($1.count, $0.target) }
}

func loginRows(_ p: AppPart, _ limit: Int) -> [LoginOut] {
    let out = p.logins.map { LoginOut(user: $0.key, failures: $0.value.count, ips: Int64($0.value.ips.count)) }
        .sorted { ($0.failures, $1.user) > ($1.failures, $0.user) }
    return Array(out.prefix(limit))
}

func slowRows(_ p: AppPart) -> [SlowOut] {
    p.slow.map { k, v in
        let ms = v.sorted()
        return SlowOut(kind: k, count: Int64(ms.count), p50Ms: pct(ms, 50), p95Ms: pct(ms, 95), maxMs: pct(ms, 100))
    }.sorted { $0.kind < $1.kind }
}

func levelRows(_ p: AppPart) -> [LevelOut] {
    p.levels.sorted { ($0.key.service, $0.key.level) < ($1.key.service, $1.key.level) }
        .map { LevelOut(service: $0.key.service, level: $0.key.level, count: $0.value) }
}

func report(_ o: Options) throws -> Report {
    let a = try readAccess(o)
    let app = try readApp(o)
    let users = try readUsers("\(o.dir)/users.db")
    let summary = Summary(
        accessLines: a.lines, badAccessLines: a.bad, botRequests: a.bots, filteredOut: a.skipped,
        requests: a.routes.values.reduce(0) { $0 + $1.requests }, appLines: app.lines, badAppLines: app.bad,
        usersSeen: Int64(a.users.count), usersInDb: Int64(a.users.keys.filter { users[$0] != nil }.count))
    return Report(
        summary: summary, status: statusRows(a), routes: routeRows(a, o.routes), hours: hourRows(a),
        topUsers: userRows(a, users, o.top), plans: planRows(a, users), countries: countryRows(a, users, o.top),
        sessions: sessionRows(a), timeouts: timeoutRows(app), failedLogins: loginRows(app, o.top),
        slowQueries: slowRows(app), levels: levelRows(app))
}

/// Pretty JSON of a report struct, fields in the order they are declared (JSONEncoder does not keep it).
func json(_ v: Any, _ indent: String = "") -> String {
    switch v {
    case let s as String:
        var out = "\""
        for u in s.unicodeScalars {
            switch u {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case "\u{8}": out += "\\b"
            case "\u{c}": out += "\\f"
            case _ where u.value < 0x20: out += String(format: "\\u%04x", u.value)
            default: out.unicodeScalars.append(u)
            }
        }
        return out + "\""
    case let n as Int64: return String(n)
    case let n as Int32: return String(n)
    case let a as [Any]:
        if a.isEmpty { return "[]" }
        let inner = indent + "  "
        return "[\n" + a.map { inner + json($0, inner) }.joined(separator: ",\n") + "\n\(indent)]"
    default:
        let fields = Mirror(reflecting: v).children
        if fields.isEmpty { return "{}" }
        let inner = indent + "  "
        return "{\n" + fields.map { inner + json(snakeCase($0.label!)) + ": " + json($0.value, inner) }
            .joined(separator: ",\n") + "\n\(indent)}"
    }
}

/// avgLatencyUs -> avg_latency_us
func snakeCase(_ name: String) -> String {
    var out = ""
    for c in name {
        if c.isUppercase {
            out += "_" + c.lowercased()
        } else {
            out.append(c)
        }
    }
    return out
}

do {
    let o = try parseOptions(Array(CommandLine.arguments.dropFirst()))
    print(json(try report(o)))
} catch {
    FileHandle.standardError.write("Error: \(error)\n".data(using: .utf8)!)
    exit(1)
}
