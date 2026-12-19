// logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
// and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
// plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//
//   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//
// DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
using System.Globalization;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using Microsoft.Data.Sqlite;
using nietras.SeparatedValues;

try
{
    var o = Options.Parse(args);
    var report = Logscope.Report(o);
    using var stdout = Console.OpenStandardOutput();
    using (var w = new Utf8JsonWriter(stdout, new JsonWriterOptions { Indented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping }))
    {
        JsonSerializer.Serialize(w, report, Json.Default.Report);
    }
    stdout.WriteByte((byte)'\n');
    return 0;
}
catch (Exception e) when (e is ArgumentException or IOException or SqliteException)
{
    Console.Error.WriteLine($"Error: {e.Message}");
    return 1;
}

record Options(string Dir, string Since, string Until, int Top, int Routes, bool Bots)
{
    const string Usage = """
        usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

          DIR        folder with access.jsonl, app.csv and users.db
          --since    only requests at or after this time prefix, e.g. 2026-03-14T06
          --until    only requests before this time prefix
          --top      rows in the top lists (10)
          --routes   rows in the route list (15)
          --bots     keep requests of crawlers
        """;

    public static Options Parse(string[] words)
    {
        var o = new Options("", "", "", 10, 15, false);
        for (int i = 0; i < words.Length; i++)
        {
            var w = words[i];
            string Value() => i + 1 < words.Length ? words[++i] : throw new ArgumentException($"{w} needs a value");
            int Number() => int.TryParse(Value(), out var n) && n >= 0 ? n : throw new ArgumentException($"{w} takes a number");
            switch (w)
            {
                case "-h" or "--help":
                    Console.WriteLine(Usage);
                    Environment.Exit(0);
                    break;
                case "--since": o = o with { Since = Value() }; break;
                case "--until": o = o with { Until = Value() }; break;
                case "--top": o = o with { Top = Number() }; break;
                case "--routes": o = o with { Routes = Number() }; break;
                case "--bots": o = o with { Bots = true }; break;
                case var s when s.StartsWith('-'): throw new ArgumentException($"unknown option {s}\n{Usage}");
                case var s when o.Dir == "": o = o with { Dir = s }; break;
                default: throw new ArgumentException($"unexpected argument {w}\n{Usage}");
            }
        }
        return o.Dir == "" ? throw new ArgumentException(Usage) : o;
    }

    public bool InRange(string ts) =>
        !(Since != "" && string.CompareOrdinal(ts, Since) < 0 || Until != "" && string.CompareOrdinal(ts, Until) >= 0);
}

/// One line of access.jsonl; other keys of the line are skipped.
record Access(string Ts, string Host, string Method, string Path, int Status, double LatencyMs, long Bytes, string User, string Ua);

class RouteAcc { public long Requests, Errors, Bytes; public List<int> Lat = []; }
class HourAcc { public long Requests, Errors; }
class UserAcc { public long Requests, Errors, LatUs; public List<long> Times = []; }
class TimeoutAcc { public long Count, TotalMs; public int MaxMs; }
class LoginAcc { public long Count; public HashSet<string> Ips = []; }
record UserInfo(string Plan, string Country);

/// What one chunk of access lines adds up to.
class AccessPart
{
    public long Lines, Bad, Bots, Skipped;
    public Dictionary<string, RouteAcc> Routes = [];
    public Dictionary<string, HourAcc> Hours = [];
    public Dictionary<int, long> Status = [];
    public Dictionary<string, UserAcc> Users = [];

    static V Get<K, V>(Dictionary<K, V> d, K k) where K : notnull where V : new()
    {
        if (!d.TryGetValue(k, out var v))
            d[k] = v = new V();
        return v;
    }

    public void Add(Access a, long secs)
    {
        bool err = a.Status >= 500;
        int us = (int)(a.LatencyMs * 1000.0 + 0.5);
        var r = Get(Routes, Logscope.RouteOf(a.Method, a.Path));
        r.Requests++;
        r.Bytes += a.Bytes;
        r.Lat.Add(us);
        var h = Get(Hours, a.Ts[..13]);
        h.Requests++;
        Status[a.Status] = Status.GetValueOrDefault(a.Status) + 1;
        if (a.User != "-")
        {
            var u = Get(Users, a.User);
            u.Requests++;
            u.LatUs += us;
            u.Times.Add(secs);
            if (err) u.Errors++;
        }
        if (err)
        {
            r.Errors++;
            h.Errors++;
        }
    }

    public void Merge(AccessPart p)
    {
        Lines += p.Lines; Bad += p.Bad; Bots += p.Bots; Skipped += p.Skipped;
        foreach (var (k, r) in p.Routes)
        {
            var t = Get(Routes, k);
            t.Requests += r.Requests; t.Errors += r.Errors; t.Bytes += r.Bytes;
            t.Lat.AddRange(r.Lat);
        }
        foreach (var (k, h) in p.Hours)
        {
            var t = Get(Hours, k);
            t.Requests += h.Requests; t.Errors += h.Errors;
        }
        foreach (var (k, n) in p.Status)
            Status[k] = Status.GetValueOrDefault(k) + n;
        foreach (var (k, u) in p.Users)
        {
            var t = Get(Users, k);
            t.Requests += u.Requests; t.Errors += u.Errors; t.LatUs += u.LatUs;
            t.Times.AddRange(u.Times);
        }
    }
}

class AppPart
{
    public long Lines, Bad;
    public Dictionary<(string Service, string Level), long> Levels = [];
    public Dictionary<string, TimeoutAcc> Timeouts = [];
    public Dictionary<string, LoginAcc> Logins = [];
    public Dictionary<string, List<int>> Slow = [];

    public void Merge(AppPart p)
    {
        Lines += p.Lines; Bad += p.Bad;
        foreach (var (k, n) in p.Levels)
            Levels[k] = Levels.GetValueOrDefault(k) + n;
        foreach (var (k, t) in p.Timeouts)
        {
            if (!Timeouts.TryGetValue(k, out var a)) { Timeouts[k] = t; continue; }
            a.Count += t.Count; a.TotalMs += t.TotalMs; a.MaxMs = Math.Max(a.MaxMs, t.MaxMs);
        }
        foreach (var (k, l) in p.Logins)
        {
            if (!Logins.TryGetValue(k, out var a)) { Logins[k] = l; continue; }
            a.Count += l.Count;
            a.Ips.UnionWith(l.Ips);
        }
        foreach (var (k, v) in p.Slow)
        {
            if (!Slow.TryGetValue(k, out var a)) Slow[k] = v;
            else a.AddRange(v);
        }
    }
}

record Summary(long AccessLines, long BadAccessLines, long BotRequests, long FilteredOut, long Requests,
    long AppLines, long BadAppLines, long UsersSeen, long UsersInDb);
record StatusOut(int Status, long Count);
record RouteOut(string Route, long Requests, long Errors, long ErrorBp, int P50Us, int P90Us, int P99Us, int MaxUs, long Bytes);
record HourOut(string Hour, long Requests, long Errors);
record UserOut(string User, long Requests, long Errors, long AvgLatencyUs, string Plan, string Country);
record PlanOut(string Plan, long Users, long Requests, long Errors, long AvgLatencyUs);
record CountryOut(string Country, long Users, long Requests);
record SessionOut(long Sessions, long Users, long RequestsPerSessionX1000, long P50DurationS, long P90DurationS, long MaxDurationS);
record TimeoutOut(string Target, long Count, long AvgMs, int MaxMs);
record LoginOut(string User, long Failures, long Ips);
record SlowOut(string Kind, long Count, int P50Ms, int P95Ms, int MaxMs);
record LevelOut(string Service, string Level, long Count);
record Report(Summary Summary, List<StatusOut> Status, List<RouteOut> Routes, List<HourOut> Hours, List<UserOut> TopUsers,
    List<PlanOut> Plans, List<CountryOut> Countries, SessionOut Sessions, List<TimeoutOut> Timeouts,
    List<LoginOut> FailedLogins, List<SlowOut> SlowQueries, List<LevelOut> Levels);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower, RespectRequiredConstructorParameters = true)]
[JsonSerializable(typeof(Access))]
[JsonSerializable(typeof(Report))]
partial class Json : JsonSerializerContext;

static partial class Logscope
{
    const long SessionGap = 1800;
    const int Chunks = 64;

    [GeneratedRegex(@"/\d+")] private static partial Regex ReId();
    [GeneratedRegex(@"bot|crawler|spider", RegexOptions.IgnoreCase)] private static partial Regex ReBot();
    [GeneratedRegex(@"timeout after (\d+)ms calling ([\w.-]+)")] private static partial Regex ReTimeout();
    [GeneratedRegex(@"login failed for user (u\d+) from (\d{1,3}(?:\.\d{1,3}){3})", RegexOptions.IgnoreCase)] private static partial Regex ReLogin();
    [GeneratedRegex(@"slow query \((\d+) ms\): (SELECT|UPDATE|INSERT|DELETE)")] private static partial Regex ReSlow();

    /// Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant).
    public static long ParseTs(string ts)
    {
        if (ts.Length < 19 || ts[4] != '-' || ts[10] != 'T')
            throw new FormatException($"bad time: {ts}");
        long Num(int a, int z) => long.Parse(ts.AsSpan(a, z - a), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture);
        long y = Num(0, 4), m = Num(5, 7), d = Num(8, 10);
        if (m <= 2) y--;
        long era = (long)Math.Floor(y / 400.0);
        long yoe = y - era * 400;
        long mp = m > 2 ? m - 3 : m + 9;
        long doy = (153 * mp + 2) / 5 + d - 1;
        long doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        long days = era * 146097 + doe - 719468;
        return days * 86400 + Num(11, 13) * 3600 + Num(14, 16) * 60 + Num(17, 19);
    }

    /// "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id".
    public static string RouteOf(string method, string path)
    {
        int q = path.IndexOf('?');
        return $"{method} {ReId().Replace(q < 0 ? path : path[..q], "/:id")}";
    }

    /// Nearest rank on a sorted list.
    static T Pct<T>(List<T> sorted, int p) where T : struct => sorted.Count == 0 ? default : sorted[(sorted.Count - 1) * p / 100];

    /// Runs scan on CHUNKS parts of n items at the same time, then merges the results in order.
    static P InChunks<P>(int n, Func<int, int, P> scan, Action<P, P> merge) where P : new()
    {
        int size = Math.Max((n + Chunks - 1) / Chunks, 1);
        var parts = new P[(n + size - 1) / size];
        Parallel.For(0, parts.Length, i => parts[i] = scan(i * size, Math.Min(i * size + size, n)));
        var all = new P();
        foreach (var p in parts) merge(all, p);
        return all;
    }

    static AccessPart ScanAccess(string[] lines, int lo, int hi, Options o)
    {
        var part = new AccessPart();
        for (int i = lo; i < hi; i++)
        {
            var line = lines[i];
            if (line.Length == 0) continue;
            part.Lines++;
            Access? a;
            try { a = JsonSerializer.Deserialize(line, Json.Default.Access); }
            catch (JsonException) { a = null; }
            if (a is null) { part.Bad++; continue; }
            if (!o.InRange(a.Ts)) { part.Skipped++; continue; }
            if (!o.Bots && ReBot().IsMatch(a.Ua)) { part.Bots++; continue; }
            long secs;
            try { secs = ParseTs(a.Ts); }
            catch (FormatException) { part.Bad++; continue; }
            part.Add(a, secs);
        }
        return part;
    }

    static AccessPart ReadAccess(Options o)
    {
        var lines = File.ReadAllText(Path.Combine(o.Dir, "access.jsonl")).Split('\n');
        return InChunks(lines.Length, (lo, hi) => ScanAccess(lines, lo, hi, o), (a, p) => a.Merge(p));
    }

    /// Some rows of app.csv: ts, host, service, level, message.
    static AppPart ScanApp(List<string[]> rows, int lo, int hi, Options o)
    {
        var part = new AppPart();
        for (int i = lo; i < hi; i++)
        {
            var row = rows[i];
            part.Lines++;
            if (row.Length != 5) { part.Bad++; continue; }
            if (!o.InRange(row[0])) continue;
            var key = (row[2], row[3]);
            part.Levels[key] = part.Levels.GetValueOrDefault(key) + 1;
            var msg = row[4];
            if (msg.StartsWith("timeout", StringComparison.Ordinal))
            {
                var c = ReTimeout().Match(msg);
                if (!c.Success) continue;
                int ms = int.TryParse(c.Groups[1].ValueSpan, out var v) ? v : 0;
                if (!part.Timeouts.TryGetValue(c.Groups[2].Value, out var t))
                    part.Timeouts[c.Groups[2].Value] = t = new TimeoutAcc();
                t.Count++;
                t.TotalMs += ms;
                t.MaxMs = Math.Max(t.MaxMs, ms);
            }
            else if (msg.StartsWith("slow", StringComparison.Ordinal))
            {
                var c = ReSlow().Match(msg);
                if (!c.Success) continue;
                if (!part.Slow.TryGetValue(c.Groups[2].Value, out var list))
                    part.Slow[c.Groups[2].Value] = list = [];
                list.Add(int.TryParse(c.Groups[1].ValueSpan, out var v) ? v : 0);
            }
            else if (ReLogin().Match(msg) is { Success: true } c)
            {
                if (!part.Logins.TryGetValue(c.Groups[1].Value, out var l))
                    part.Logins[c.Groups[1].Value] = l = new LoginAcc();
                l.Count++;
                l.Ips.Add(c.Groups[2].Value);
            }
        }
        return part;
    }

    static AppPart ReadApp(Options o)
    {
        using var reader = Sep.Reader(r => r with { Unescape = true, DisableColCountCheck = true })
            .FromFile(Path.Combine(o.Dir, "app.csv"));
        var rows = new List<string[]>();
        foreach (var row in reader)
        {
            var cells = new string[row.ColCount];
            for (int i = 0; i < cells.Length; i++) cells[i] = row[i].ToString();
            rows.Add(cells);
        }
        return InChunks(rows.Count, (lo, hi) => ScanApp(rows, lo, hi, o), (a, p) => a.Merge(p));
    }

    static Dictionary<string, UserInfo> ReadUsers(string path)
    {
        using var db = new SqliteConnection($"Data Source={path};Mode=ReadOnly");
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = "select id, plan, country from users";
        using var r = cmd.ExecuteReader();
        var users = new Dictionary<string, UserInfo>();
        while (r.Read())
            users[r.GetString(0)] = new UserInfo(r.GetString(1), r.GetString(2));
        return users;
    }

    static List<T> Top<T>(List<T> xs, int limit) => xs.Count > limit ? xs[..limit] : xs;

    static List<RouteOut> RouteRows(AccessPart a, int limit)
    {
        var rows = a.Routes.AsParallel().Select(kv =>
        {
            var (name, r) = kv;
            var lat = new List<int>(r.Lat);
            lat.Sort();
            return new RouteOut(name, r.Requests, r.Errors, r.Errors * 10000 / r.Requests,
                Pct(lat, 50), Pct(lat, 90), Pct(lat, 99), Pct(lat, 100), r.Bytes);
        }).ToList();
        rows.Sort((x, y) => y.Requests != x.Requests ? y.Requests.CompareTo(x.Requests) : string.CompareOrdinal(x.Route, y.Route));
        return Top(rows, limit);
    }

    static List<HourOut> HourRows(AccessPart a) =>
        a.Hours.Select(kv => new HourOut(kv.Key, kv.Value.Requests, kv.Value.Errors)).OrderBy(h => h.Hour, StringComparer.Ordinal).ToList();

    static List<StatusOut> StatusRows(AccessPart a) =>
        a.Status.Select(kv => new StatusOut(kv.Key, kv.Value)).OrderBy(s => s.Status).ToList();

    static UserInfo InfoOf(Dictionary<string, UserInfo> users, string id) =>
        users.GetValueOrDefault(id) ?? new UserInfo("unknown", "unknown");

    static List<UserOut> UserRows(AccessPart a, Dictionary<string, UserInfo> users, int limit) =>
        a.Users.OrderByDescending(kv => kv.Value.Requests).ThenBy(kv => kv.Key, StringComparer.Ordinal).Take(limit)
            .Select(kv =>
            {
                var (id, u) = kv;
                var info = InfoOf(users, id);
                return new UserOut(id, u.Requests, u.Errors, u.LatUs / u.Requests, info.Plan, info.Country);
            }).ToList();

    static List<PlanOut> PlanRows(AccessPart a, Dictionary<string, UserInfo> users) =>
        a.Users.GroupBy(kv => InfoOf(users, kv.Key).Plan).OrderBy(g => g.Key, StringComparer.Ordinal)
            .Select(g =>
            {
                long requests = g.Sum(kv => kv.Value.Requests);
                return new PlanOut(g.Key, g.Count(), requests, g.Sum(kv => kv.Value.Errors), g.Sum(kv => kv.Value.LatUs) / requests);
            }).ToList();

    static List<CountryOut> CountryRows(AccessPart a, Dictionary<string, UserInfo> users, int limit) =>
        a.Users.GroupBy(kv => InfoOf(users, kv.Key).Country)
            .Select(g => new CountryOut(g.Key, g.Count(), g.Sum(kv => kv.Value.Requests)))
            .OrderByDescending(c => c.Requests).ThenBy(c => c.Country, StringComparer.Ordinal).Take(limit).ToList();

    /// A session ends after SessionGap seconds without a request.
    static SessionOut SessionRows(AccessPart a)
    {
        var all = a.Users.Values.AsParallel().SelectMany(u =>
        {
            var t = new List<long>(u.Times);
            t.Sort();
            var durs = new List<long>();
            long start = t[0];
            for (int i = 1; i < t.Count; i++)
            {
                if (t[i] - t[i - 1] > SessionGap)
                {
                    durs.Add(t[i - 1] - start);
                    start = t[i];
                }
            }
            durs.Add(t[^1] - start);
            return durs;
        }).ToList();
        all.Sort();
        long requests = a.Users.Values.Sum(u => u.Requests);
        long n = all.Count;
        return new SessionOut(n, a.Users.Count, requests * 1000 / Math.Max(n, 1), Pct(all, 50), Pct(all, 90), Pct(all, 100));
    }

    static List<TimeoutOut> TimeoutRows(AppPart p) =>
        p.Timeouts.Select(kv => new TimeoutOut(kv.Key, kv.Value.Count, kv.Value.TotalMs / kv.Value.Count, kv.Value.MaxMs))
            .OrderByDescending(t => t.Count).ThenBy(t => t.Target, StringComparer.Ordinal).ToList();

    static List<LoginOut> LoginRows(AppPart p, int limit) =>
        p.Logins.Select(kv => new LoginOut(kv.Key, kv.Value.Count, kv.Value.Ips.Count))
            .OrderByDescending(l => l.Failures).ThenBy(l => l.User, StringComparer.Ordinal).Take(limit).ToList();

    static List<SlowOut> SlowRows(AppPart p) =>
        p.Slow.Select(kv =>
        {
            var ms = new List<int>(kv.Value);
            ms.Sort();
            return new SlowOut(kv.Key, ms.Count, Pct(ms, 50), Pct(ms, 95), Pct(ms, 100));
        }).OrderBy(s => s.Kind, StringComparer.Ordinal).ToList();

    static List<LevelOut> LevelRows(AppPart p) =>
        p.Levels.OrderBy(kv => kv.Key.Service, StringComparer.Ordinal).ThenBy(kv => kv.Key.Level, StringComparer.Ordinal)
            .Select(kv => new LevelOut(kv.Key.Service, kv.Key.Level, kv.Value)).ToList();

    public static Report Report(Options o)
    {
        var a = ReadAccess(o);
        var app = ReadApp(o);
        var users = ReadUsers(Path.Combine(o.Dir, "users.db"));
        var summary = new Summary(a.Lines, a.Bad, a.Bots, a.Skipped, a.Routes.Values.Sum(r => r.Requests), app.Lines, app.Bad,
            a.Users.Count, a.Users.Keys.Count(users.ContainsKey));
        return new Report(summary, StatusRows(a), RouteRows(a, o.Routes), HourRows(a), UserRows(a, users, o.Top), PlanRows(a, users),
            CountryRows(a, users, o.Top), SessionRows(a), TimeoutRows(app), LoginRows(app, o.Top), SlowRows(app), LevelRows(app));
    }
}
