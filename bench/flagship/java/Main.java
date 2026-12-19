// logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
// and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
// plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//
//   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//
// DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.core.util.DefaultIndenter;
import com.fasterxml.jackson.core.util.DefaultPrettyPrinter;
import com.fasterxml.jackson.core.util.Separators;
import com.fasterxml.jackson.databind.DeserializationFeature;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.ObjectReader;
import com.fasterxml.jackson.databind.PropertyNamingStrategies;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.sql.DriverManager;
import java.sql.SQLException;
import java.util.*;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.IntStream;
import java.util.stream.LongStream;
import org.apache.commons.csv.CSVFormat;
import org.apache.commons.csv.CSVRecord;

public class Main {
    static final Pattern RE_ID = Pattern.compile("/\\d+");
    static final Pattern RE_BOT = Pattern.compile("(?i)bot|crawler|spider");
    static final Pattern RE_TIMEOUT = Pattern.compile("timeout after (\\d+)ms calling ([\\w.-]+)");
    static final Pattern RE_LOGIN = Pattern.compile("(?i)login failed for user (u\\d+) from (\\d{1,3}(?:\\.\\d{1,3}){3})");
    static final Pattern RE_SLOW = Pattern.compile("slow query \\((\\d+) ms\\): (SELECT|UPDATE|INSERT|DELETE)");
    static final long SESSION_GAP = 1800;
    static final int CHUNKS = 64;
    static final ObjectMapper JSON = new ObjectMapper()
            .setPropertyNamingStrategy(PropertyNamingStrategies.SNAKE_CASE)
            .disable(DeserializationFeature.FAIL_ON_UNKNOWN_PROPERTIES)
            .enable(DeserializationFeature.FAIL_ON_MISSING_CREATOR_PROPERTIES, DeserializationFeature.FAIL_ON_NULL_FOR_PRIMITIVES,
                    DeserializationFeature.FAIL_ON_TRAILING_TOKENS);
    static final ObjectReader ACCESS = JSON.readerFor(Access.class);

    static final String USAGE = """
            usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

              DIR        folder with access.jsonl, app.csv and users.db
              --since    only requests at or after this time prefix, e.g. 2026-03-14T06
              --until    only requests before this time prefix
              --top      rows in the top lists (10)
              --routes   rows in the route list (15)
              --bots     keep requests of crawlers""";

    static final class Options {
        String dir = "", since = "", until = "";
        int top = 10, routes = 15;
        boolean bots;

        boolean inRange(String ts) {
            return !(!since.isEmpty() && ts.compareTo(since) < 0 || !until.isEmpty() && ts.compareTo(until) >= 0);
        }
    }

    /** One line of access.jsonl; other keys of the line are skipped. */
    record Access(String ts, String host, String method, String path, int status, double latencyMs, long bytes, String user, String ua) {}

    static final class RouteAcc { long requests, errors, bytes; List<Integer> lat = new ArrayList<>(); }
    static final class HourAcc { long requests, errors; }
    static final class UserAcc { long requests, errors, latUs; List<Long> times = new ArrayList<>(); }
    static final class TimeoutAcc { long count, totalMs; int maxMs; }
    static final class LoginAcc { long count; Set<String> ips = new HashSet<>(); }
    record UserInfo(String plan, String country) {}
    record LevelKey(String service, String level) {}

    /** What one chunk of access lines adds up to. */
    static final class AccessPart {
        long lines, bad, bots, skipped;
        Map<String, RouteAcc> routes = new HashMap<>();
        Map<String, HourAcc> hours = new HashMap<>();
        Map<Integer, Long> status = new HashMap<>();
        Map<String, UserAcc> users = new HashMap<>();

        void add(Access a, long secs) {
            boolean err = a.status() >= 500;
            int us = (int) (a.latencyMs() * 1000.0 + 0.5);
            RouteAcc r = routes.computeIfAbsent(routeOf(a.method(), a.path()), k -> new RouteAcc());
            r.requests++;
            r.bytes += a.bytes();
            r.lat.add(us);
            HourAcc h = hours.computeIfAbsent(a.ts().substring(0, 13), k -> new HourAcc());
            h.requests++;
            status.merge(a.status(), 1L, Long::sum);
            if (!a.user().equals("-")) {
                UserAcc u = users.computeIfAbsent(a.user(), k -> new UserAcc());
                u.requests++;
                u.latUs += us;
                u.times.add(secs);
                if (err) u.errors++;
            }
            if (err) {
                r.errors++;
                h.errors++;
            }
        }

        void merge(AccessPart p) {
            lines += p.lines;
            bad += p.bad;
            bots += p.bots;
            skipped += p.skipped;
            p.routes.forEach((k, r) -> {
                RouteAcc t = routes.computeIfAbsent(k, x -> new RouteAcc());
                t.requests += r.requests;
                t.errors += r.errors;
                t.bytes += r.bytes;
                t.lat.addAll(r.lat);
            });
            p.hours.forEach((k, h) -> {
                HourAcc t = hours.computeIfAbsent(k, x -> new HourAcc());
                t.requests += h.requests;
                t.errors += h.errors;
            });
            p.status.forEach((k, n) -> status.merge(k, n, Long::sum));
            p.users.forEach((k, u) -> {
                UserAcc t = users.computeIfAbsent(k, x -> new UserAcc());
                t.requests += u.requests;
                t.errors += u.errors;
                t.latUs += u.latUs;
                t.times.addAll(u.times);
            });
        }
    }

    static final class AppPart {
        long lines, bad;
        Map<LevelKey, Long> levels = new HashMap<>();
        Map<String, TimeoutAcc> timeouts = new HashMap<>();
        Map<String, LoginAcc> logins = new HashMap<>();
        Map<String, List<Integer>> slow = new HashMap<>();

        void merge(AppPart p) {
            lines += p.lines;
            bad += p.bad;
            p.levels.forEach((k, n) -> levels.merge(k, n, Long::sum));
            p.timeouts.forEach((k, t) -> {
                TimeoutAcc a = timeouts.computeIfAbsent(k, x -> new TimeoutAcc());
                a.count += t.count;
                a.totalMs += t.totalMs;
                a.maxMs = Math.max(a.maxMs, t.maxMs);
            });
            p.logins.forEach((k, l) -> {
                LoginAcc a = logins.computeIfAbsent(k, x -> new LoginAcc());
                a.count += l.count;
                a.ips.addAll(l.ips);
            });
            p.slow.forEach((k, v) -> slow.computeIfAbsent(k, x -> new ArrayList<>()).addAll(v));
        }
    }

    record Summary(long accessLines, long badAccessLines, long botRequests, long filteredOut, long requests,
                   long appLines, long badAppLines, long usersSeen, long usersInDb) {}
    record StatusOut(int status, long count) {}
    record RouteOut(String route, long requests, long errors, long errorBp, int p50Us, int p90Us, int p99Us, int maxUs, long bytes) {}
    record HourOut(String hour, long requests, long errors) {}
    record UserOut(String user, long requests, long errors, long avgLatencyUs, String plan, String country) {}
    record PlanOut(String plan, long users, long requests, long errors, long avgLatencyUs) {}
    record CountryOut(String country, long users, long requests) {}
    record SessionOut(long sessions, long users, long requestsPerSessionX1000, long p50DurationS, long p90DurationS, long maxDurationS) {}
    record TimeoutOut(String target, long count, long avgMs, int maxMs) {}
    record LoginOut(String user, long failures, long ips) {}
    record SlowOut(String kind, long count, int p50Ms, int p95Ms, int maxMs) {}
    record LevelOut(String service, String level, long count) {}
    record Report(Summary summary, List<StatusOut> status, List<RouteOut> routes, List<HourOut> hours, List<UserOut> topUsers,
                  List<PlanOut> plans, List<CountryOut> countries, SessionOut sessions, List<TimeoutOut> timeouts,
                  List<LoginOut> failedLogins, List<SlowOut> slowQueries, List<LevelOut> levels) {}

    static Options parseOptions(String[] words) {
        Options o = new Options();
        for (int i = 0; i < words.length; i++) {
            String w = words[i];
            if (w.equals("-h") || w.equals("--help")) {
                System.out.println(USAGE);
                System.exit(0);
            } else if (w.equals("--bots")) {
                o.bots = true;
            } else if (Set.of("--since", "--until", "--top", "--routes").contains(w)) {
                if (++i >= words.length) throw new IllegalArgumentException(w + " needs a value");
                String v = words[i];
                switch (w) {
                    case "--since" -> o.since = v;
                    case "--until" -> o.until = v;
                    default -> {
                        int n;
                        try {
                            n = Integer.parseInt(v);
                        } catch (NumberFormatException e) {
                            n = -1;
                        }
                        if (n < 0) throw new IllegalArgumentException(w + " takes a number");
                        if (w.equals("--top")) o.top = n;
                        else o.routes = n;
                    }
                }
            } else if (w.startsWith("-")) {
                throw new IllegalArgumentException("unknown option " + w + "\n" + USAGE);
            } else if (o.dir.isEmpty()) {
                o.dir = w;
            } else {
                throw new IllegalArgumentException("unexpected argument " + w + "\n" + USAGE);
            }
        }
        if (o.dir.isEmpty()) throw new IllegalArgumentException(USAGE);
        return o;
    }

    /** Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant). */
    static long parseTs(String ts) {
        if (ts.length() < 19 || ts.charAt(4) != '-' || ts.charAt(10) != 'T') throw new NumberFormatException("bad time: " + ts);
        long y = Long.parseLong(ts, 0, 4, 10), m = Long.parseLong(ts, 5, 7, 10), d = Long.parseLong(ts, 8, 10, 10);
        if (m <= 2) y--;
        long era = Math.floorDiv(y, 400);
        long yoe = y - era * 400;
        long mp = m > 2 ? m - 3 : m + 9;
        long doy = (153 * mp + 2) / 5 + d - 1;
        long doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        long days = era * 146097 + doe - 719468;
        return days * 86400 + Long.parseLong(ts, 11, 13, 10) * 3600 + Long.parseLong(ts, 14, 16, 10) * 60 + Long.parseLong(ts, 17, 19, 10);
    }

    /** "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id". */
    static String routeOf(String method, String path) {
        int q = path.indexOf('?');
        return method + " " + RE_ID.matcher(q < 0 ? path : path.substring(0, q)).replaceAll("/:id");
    }

    /** Nearest rank on a sorted array. */
    static int pct(int[] sorted, int p) {
        return sorted.length == 0 ? 0 : sorted[(sorted.length - 1) * p / 100];
    }

    static long pct(long[] sorted, int p) {
        return sorted.length == 0 ? 0 : sorted[(sorted.length - 1) * p / 100];
    }

    static int toInt(String s) {
        try {
            return Integer.parseInt(s);
        } catch (NumberFormatException e) {
            return 0;
        }
    }

    /** Runs scan on CHUNKS parts of n items at the same time, then merges the results in order. */
    static <P> P inChunks(int n, P all, BiFunction<Integer, Integer, P> scan, BiConsumer<P, P> merge) {
        int size = Math.max((n + CHUNKS - 1) / CHUNKS, 1);
        List<P> parts = IntStream.range(0, (n + size - 1) / size).parallel()
                .mapToObj(i -> scan.apply(i * size, Math.min(i * size + size, n))).toList();
        parts.forEach(p -> merge.accept(all, p));
        return all;
    }

    static AccessPart scanAccess(List<String> lines, Options o) {
        AccessPart part = new AccessPart();
        for (String line : lines) {
            if (line.isEmpty()) continue;
            part.lines++;
            Access a;
            try {
                a = ACCESS.readValue(line);
            } catch (JsonProcessingException e) {
                part.bad++;
                continue;
            }
            if (!o.inRange(a.ts())) {
                part.skipped++;
                continue;
            }
            if (!o.bots && RE_BOT.matcher(a.ua()).find()) {
                part.bots++;
                continue;
            }
            long secs;
            try {
                secs = parseTs(a.ts());
            } catch (NumberFormatException e) {
                part.bad++;
                continue;
            }
            part.add(a, secs);
        }
        return part;
    }

    static AccessPart readAccess(Options o) throws IOException {
        List<String> lines = Arrays.asList(Files.readString(Path.of(o.dir, "access.jsonl")).split("\n", -1));
        return inChunks(lines.size(), new AccessPart(), (lo, hi) -> scanAccess(lines.subList(lo, hi), o), AccessPart::merge);
    }

    /** Some rows of app.csv: ts, host, service, level, message. */
    static AppPart scanApp(List<String[]> rows, Options o) {
        AppPart part = new AppPart();
        for (String[] row : rows) {
            part.lines++;
            if (row.length != 5) {
                part.bad++;
                continue;
            }
            if (!o.inRange(row[0])) continue;
            part.levels.merge(new LevelKey(row[2], row[3]), 1L, Long::sum);
            String msg = row[4];
            Matcher c;
            if (msg.startsWith("timeout")) {
                if ((c = RE_TIMEOUT.matcher(msg)).find()) {
                    int ms = toInt(c.group(1));
                    TimeoutAcc t = part.timeouts.computeIfAbsent(c.group(2), k -> new TimeoutAcc());
                    t.count++;
                    t.totalMs += ms;
                    t.maxMs = Math.max(t.maxMs, ms);
                }
            } else if (msg.startsWith("slow")) {
                if ((c = RE_SLOW.matcher(msg)).find())
                    part.slow.computeIfAbsent(c.group(2), k -> new ArrayList<>()).add(toInt(c.group(1)));
            } else if ((c = RE_LOGIN.matcher(msg)).find()) {
                LoginAcc l = part.logins.computeIfAbsent(c.group(1), k -> new LoginAcc());
                l.count++;
                l.ips.add(c.group(2));
            }
        }
        return part;
    }

    static AppPart readApp(Options o) throws IOException {
        List<String[]> rows = new ArrayList<>();
        try (var parser = CSVFormat.RFC4180.builder().setHeader().setSkipHeaderRecord(true).get()
                .parse(Files.newBufferedReader(Path.of(o.dir, "app.csv")))) {
            for (CSVRecord r : parser) rows.add(r.values());
        }
        return inChunks(rows.size(), new AppPart(), (lo, hi) -> scanApp(rows.subList(lo, hi), o), AppPart::merge);
    }

    static Map<String, UserInfo> readUsers(Path path) throws SQLException {
        Map<String, UserInfo> users = new HashMap<>();
        try (var db = DriverManager.getConnection("jdbc:sqlite:" + path);
             var st = db.prepareStatement("select id, plan, country from users");
             var rs = st.executeQuery()) {
            while (rs.next()) users.put(rs.getString(1), new UserInfo(rs.getString(2), rs.getString(3)));
        }
        return users;
    }

    static <T> List<T> take(List<T> xs, int limit) {
        return xs.size() > limit ? xs.subList(0, limit) : xs;
    }

    static List<RouteOut> routeRows(AccessPart a, int limit) {
        List<RouteOut> out = a.routes.entrySet().parallelStream().map(e -> {
            RouteAcc r = e.getValue();
            int[] lat = r.lat.stream().mapToInt(Integer::intValue).sorted().toArray();
            return new RouteOut(e.getKey(), r.requests, r.errors, r.errors * 10000 / r.requests,
                    pct(lat, 50), pct(lat, 90), pct(lat, 99), pct(lat, 100), r.bytes);
        }).sorted(Comparator.comparingLong(RouteOut::requests).reversed().thenComparing(RouteOut::route)).toList();
        return take(out, limit);
    }

    static List<HourOut> hourRows(AccessPart a) {
        return a.hours.entrySet().stream().map(e -> new HourOut(e.getKey(), e.getValue().requests, e.getValue().errors))
                .sorted(Comparator.comparing(HourOut::hour)).toList();
    }

    static List<StatusOut> statusRows(AccessPart a) {
        return a.status.entrySet().stream().map(e -> new StatusOut(e.getKey(), e.getValue()))
                .sorted(Comparator.comparingInt(StatusOut::status)).toList();
    }

    static UserInfo infoOf(Map<String, UserInfo> users, String id) {
        return users.getOrDefault(id, new UserInfo("unknown", "unknown"));
    }

    static List<UserOut> userRows(AccessPart a, Map<String, UserInfo> users, int limit) {
        return a.users.entrySet().stream()
                .sorted(Comparator.<Map.Entry<String, UserAcc>>comparingLong(e -> -e.getValue().requests).thenComparing(Map.Entry::getKey))
                .limit(limit).map(e -> {
                    UserAcc u = e.getValue();
                    UserInfo info = infoOf(users, e.getKey());
                    return new UserOut(e.getKey(), u.requests, u.errors, u.latUs / u.requests, info.plan(), info.country());
                }).toList();
    }

    static List<PlanOut> planRows(AccessPart a, Map<String, UserInfo> users) {
        Map<String, long[]> plans = new TreeMap<>(); // users, requests, errors, latency
        a.users.forEach((id, u) -> {
            long[] p = plans.computeIfAbsent(infoOf(users, id).plan(), k -> new long[4]);
            p[0]++;
            p[1] += u.requests;
            p[2] += u.errors;
            p[3] += u.latUs;
        });
        return plans.entrySet().stream().map(e -> {
            long[] p = e.getValue();
            return new PlanOut(e.getKey(), p[0], p[1], p[2], p[3] / p[1]);
        }).toList();
    }

    static List<CountryOut> countryRows(AccessPart a, Map<String, UserInfo> users, int limit) {
        Map<String, long[]> by = new HashMap<>();
        a.users.forEach((id, u) -> {
            long[] c = by.computeIfAbsent(infoOf(users, id).country(), k -> new long[2]);
            c[0]++;
            c[1] += u.requests;
        });
        return by.entrySet().stream().map(e -> new CountryOut(e.getKey(), e.getValue()[0], e.getValue()[1]))
                .sorted(Comparator.comparingLong(CountryOut::requests).reversed().thenComparing(CountryOut::country))
                .limit(limit).toList();
    }

    /** A session ends after SESSION_GAP seconds without a request. */
    static SessionOut sessionRows(AccessPart a) {
        long[] all = a.users.values().parallelStream().flatMapToLong(u -> {
            long[] t = u.times.stream().mapToLong(Long::longValue).sorted().toArray();
            LongStream.Builder durs = LongStream.builder();
            long start = t[0];
            for (int i = 1; i < t.length; i++) {
                if (t[i] - t[i - 1] > SESSION_GAP) {
                    durs.add(t[i - 1] - start);
                    start = t[i];
                }
            }
            durs.add(t[t.length - 1] - start);
            return durs.build();
        }).sorted().toArray();
        long requests = a.users.values().stream().mapToLong(u -> u.requests).sum();
        long n = all.length;
        return new SessionOut(n, a.users.size(), requests * 1000 / Math.max(n, 1), pct(all, 50), pct(all, 90), pct(all, 100));
    }

    static List<TimeoutOut> timeoutRows(AppPart p) {
        return p.timeouts.entrySet().stream()
                .map(e -> new TimeoutOut(e.getKey(), e.getValue().count, e.getValue().totalMs / e.getValue().count, e.getValue().maxMs))
                .sorted(Comparator.comparingLong(TimeoutOut::count).reversed().thenComparing(TimeoutOut::target)).toList();
    }

    static List<LoginOut> loginRows(AppPart p, int limit) {
        return p.logins.entrySet().stream().map(e -> new LoginOut(e.getKey(), e.getValue().count, e.getValue().ips.size()))
                .sorted(Comparator.comparingLong(LoginOut::failures).reversed().thenComparing(LoginOut::user)).limit(limit).toList();
    }

    static List<SlowOut> slowRows(AppPart p) {
        return p.slow.entrySet().stream().map(e -> {
            int[] ms = e.getValue().stream().mapToInt(Integer::intValue).sorted().toArray();
            return new SlowOut(e.getKey(), ms.length, pct(ms, 50), pct(ms, 95), pct(ms, 100));
        }).sorted(Comparator.comparing(SlowOut::kind)).toList();
    }

    static List<LevelOut> levelRows(AppPart p) {
        return p.levels.entrySet().stream().map(e -> new LevelOut(e.getKey().service(), e.getKey().level(), e.getValue()))
                .sorted(Comparator.comparing(LevelOut::service).thenComparing(LevelOut::level)).toList();
    }

    static Report report(Options o) throws IOException, SQLException {
        AccessPart a = readAccess(o);
        AppPart app = readApp(o);
        Map<String, UserInfo> users = readUsers(Path.of(o.dir, "users.db"));
        var summary = new Summary(a.lines, a.bad, a.bots, a.skipped, a.routes.values().stream().mapToLong(r -> r.requests).sum(),
                app.lines, app.bad, a.users.size(), a.users.keySet().stream().filter(users::containsKey).count());
        return new Report(summary, statusRows(a), routeRows(a, o.routes), hourRows(a), userRows(a, users, o.top), planRows(a, users),
                countryRows(a, users, o.top), sessionRows(a), timeoutRows(app), loginRows(app, o.top), slowRows(app), levelRows(app));
    }

    public static void main(String[] args) {
        try {
            Report r = report(parseOptions(args));
            var pretty = new DefaultPrettyPrinter(Separators.createDefaultInstance()
                    .withObjectFieldValueSpacing(Separators.Spacing.AFTER).withArrayEmptySeparator("").withObjectEmptySeparator(""));
            pretty.indentArraysWith(DefaultIndenter.SYSTEM_LINEFEED_INSTANCE);
            System.out.println(JSON.writer(pretty).writeValueAsString(r));
        } catch (IllegalArgumentException | IOException | SQLException e) {
            System.err.println("Error: " + e.getMessage());
            System.exit(1);
        }
    }
}
