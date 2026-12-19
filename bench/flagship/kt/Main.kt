// logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
// and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
// plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//
//   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//
// DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
import com.fasterxml.jackson.core.JsonProcessingException
import com.fasterxml.jackson.core.util.DefaultIndenter
import com.fasterxml.jackson.core.util.DefaultPrettyPrinter
import com.fasterxml.jackson.core.util.Separators
import com.fasterxml.jackson.databind.DeserializationFeature
import com.fasterxml.jackson.databind.PropertyNamingStrategies
import com.fasterxml.jackson.module.kotlin.jacksonObjectMapper
import com.fasterxml.jackson.module.kotlin.readValue
import java.io.File
import java.sql.DriverManager
import kotlin.system.exitProcess
import org.apache.commons.csv.CSVFormat

val RE_ID = Regex("""/\d+""")
val RE_BOT = Regex("bot|crawler|spider", RegexOption.IGNORE_CASE)
val RE_TIMEOUT = Regex("""timeout after (\d+)ms calling ([\w.-]+)""")
val RE_LOGIN = Regex("""login failed for user (u\d+) from (\d{1,3}(?:\.\d{1,3}){3})""", RegexOption.IGNORE_CASE)
val RE_SLOW = Regex("""slow query \((\d+) ms\): (SELECT|UPDATE|INSERT|DELETE)""")
const val SESSION_GAP = 1800L
const val CHUNKS = 64

val JSON = jacksonObjectMapper()
    .setPropertyNamingStrategy(PropertyNamingStrategies.SNAKE_CASE)
    .disable(DeserializationFeature.FAIL_ON_UNKNOWN_PROPERTIES)
    .enable(DeserializationFeature.FAIL_ON_NULL_FOR_PRIMITIVES, DeserializationFeature.FAIL_ON_TRAILING_TOKENS)

val USAGE = """
    usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

      DIR        folder with access.jsonl, app.csv and users.db
      --since    only requests at or after this time prefix, e.g. 2026-03-14T06
      --until    only requests before this time prefix
      --top      rows in the top lists (10)
      --routes   rows in the route list (15)
      --bots     keep requests of crawlers
""".trimIndent()

class UsageError(message: String) : Exception(message)

data class Options(
    val dir: String = "", val since: String = "", val until: String = "",
    val top: Int = 10, val routes: Int = 15, val bots: Boolean = false,
) {
    fun inRange(ts: String) = !(since.isNotEmpty() && ts < since || until.isNotEmpty() && ts >= until)
}

/** One line of access.jsonl; other keys of the line are skipped. */
data class Access(
    val ts: String, val host: String, val method: String, val path: String, val status: Int,
    val latencyMs: Double, val bytes: Long, val user: String, val ua: String,
)

class RouteAcc { var requests = 0L; var errors = 0L; var bytes = 0L; val lat = ArrayList<Int>() }
class HourAcc { var requests = 0L; var errors = 0L }
class UserAcc { var requests = 0L; var errors = 0L; var latUs = 0L; val times = ArrayList<Long>() }
class TimeoutAcc { var count = 0L; var totalMs = 0L; var maxMs = 0 }
class LoginAcc { var count = 0L; val ips = HashSet<String>() }
data class UserInfo(val plan: String, val country: String)

/** What one chunk of access lines adds up to. */
class AccessPart {
    var lines = 0L; var bad = 0L; var bots = 0L; var skipped = 0L
    val routes = HashMap<String, RouteAcc>()
    val hours = HashMap<String, HourAcc>()
    val status = HashMap<Int, Long>()
    val users = HashMap<String, UserAcc>()

    fun add(a: Access, secs: Long) {
        val err = a.status >= 500
        val us = (a.latencyMs * 1000.0 + 0.5).toInt()
        val r = routes.getOrPut(routeOf(a.method, a.path)) { RouteAcc() }
        r.requests++
        r.bytes += a.bytes
        r.lat += us
        val h = hours.getOrPut(a.ts.substring(0, 13)) { HourAcc() }
        h.requests++
        status.merge(a.status, 1L, Long::plus)
        if (a.user != "-") {
            val u = users.getOrPut(a.user) { UserAcc() }
            u.requests++
            u.latUs += us
            u.times += secs
            if (err) u.errors++
        }
        if (err) {
            r.errors++
            h.errors++
        }
    }

    fun merge(p: AccessPart) {
        lines += p.lines; bad += p.bad; bots += p.bots; skipped += p.skipped
        for ((k, r) in p.routes) {
            val t = routes.getOrPut(k) { RouteAcc() }
            t.requests += r.requests; t.errors += r.errors; t.bytes += r.bytes
            t.lat += r.lat
        }
        for ((k, h) in p.hours) {
            val t = hours.getOrPut(k) { HourAcc() }
            t.requests += h.requests; t.errors += h.errors
        }
        for ((k, n) in p.status) status.merge(k, n, Long::plus)
        for ((k, u) in p.users) {
            val t = users.getOrPut(k) { UserAcc() }
            t.requests += u.requests; t.errors += u.errors; t.latUs += u.latUs
            t.times += u.times
        }
    }
}

class AppPart {
    var lines = 0L; var bad = 0L
    val levels = HashMap<Pair<String, String>, Long>()
    val timeouts = HashMap<String, TimeoutAcc>()
    val logins = HashMap<String, LoginAcc>()
    val slow = HashMap<String, ArrayList<Int>>()

    fun merge(p: AppPart) {
        lines += p.lines; bad += p.bad
        for ((k, n) in p.levels) levels.merge(k, n, Long::plus)
        for ((k, t) in p.timeouts) {
            val a = timeouts.getOrPut(k) { TimeoutAcc() }
            a.count += t.count; a.totalMs += t.totalMs; a.maxMs = maxOf(a.maxMs, t.maxMs)
        }
        for ((k, l) in p.logins) {
            val a = logins.getOrPut(k) { LoginAcc() }
            a.count += l.count
            a.ips += l.ips
        }
        for ((k, v) in p.slow) slow.getOrPut(k) { ArrayList() } += v
    }
}

data class Summary(
    val accessLines: Long, val badAccessLines: Long, val botRequests: Long, val filteredOut: Long, val requests: Long,
    val appLines: Long, val badAppLines: Long, val usersSeen: Long, val usersInDb: Long,
)
data class StatusOut(val status: Int, val count: Long)
data class RouteOut(
    val route: String, val requests: Long, val errors: Long, val errorBp: Long,
    val p50Us: Int, val p90Us: Int, val p99Us: Int, val maxUs: Int, val bytes: Long,
)
data class HourOut(val hour: String, val requests: Long, val errors: Long)
data class UserOut(val user: String, val requests: Long, val errors: Long, val avgLatencyUs: Long, val plan: String, val country: String)
data class PlanOut(val plan: String, val users: Long, val requests: Long, val errors: Long, val avgLatencyUs: Long)
data class CountryOut(val country: String, val users: Long, val requests: Long)
data class SessionOut(
    val sessions: Long, val users: Long, val requestsPerSessionX1000: Long,
    val p50DurationS: Long, val p90DurationS: Long, val maxDurationS: Long,
)
data class TimeoutOut(val target: String, val count: Long, val avgMs: Long, val maxMs: Int)
data class LoginOut(val user: String, val failures: Long, val ips: Long)
data class SlowOut(val kind: String, val count: Long, val p50Ms: Int, val p95Ms: Int, val maxMs: Int)
data class LevelOut(val service: String, val level: String, val count: Long)
data class Report(
    val summary: Summary, val status: List<StatusOut>, val routes: List<RouteOut>, val hours: List<HourOut>,
    val topUsers: List<UserOut>, val plans: List<PlanOut>, val countries: List<CountryOut>, val sessions: SessionOut,
    val timeouts: List<TimeoutOut>, val failedLogins: List<LoginOut>, val slowQueries: List<SlowOut>, val levels: List<LevelOut>,
)

fun parseOptions(words: List<String>): Options {
    var o = Options()
    val it = words.iterator()
    while (it.hasNext()) {
        val w = it.next()
        fun value() = if (it.hasNext()) it.next() else throw UsageError("$w needs a value")
        fun number() = value().toIntOrNull()?.takeIf { it >= 0 } ?: throw UsageError("$w takes a number")
        o = when {
            w == "-h" || w == "--help" -> {
                println(USAGE)
                exitProcess(0)
            }
            w == "--since" -> o.copy(since = value())
            w == "--until" -> o.copy(until = value())
            w == "--top" -> o.copy(top = number())
            w == "--routes" -> o.copy(routes = number())
            w == "--bots" -> o.copy(bots = true)
            w.startsWith("-") -> throw UsageError("unknown option $w\n$USAGE")
            o.dir.isEmpty() -> o.copy(dir = w)
            else -> throw UsageError("unexpected argument $w\n$USAGE")
        }
    }
    if (o.dir.isEmpty()) throw UsageError(USAGE)
    return o
}

/** Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant). */
fun parseTs(ts: String): Long {
    require(ts.length >= 19 && ts[4] == '-' && ts[10] == 'T') { "bad time: $ts" }
    fun num(a: Int, z: Int) = ts.substring(a, z).toLong()
    var y = num(0, 4)
    val m = num(5, 7)
    val d = num(8, 10)
    if (m <= 2) y--
    val era = Math.floorDiv(y, 400L)
    val yoe = y - era * 400
    val mp = if (m > 2) m - 3 else m + 9
    val doy = (153 * mp + 2) / 5 + d - 1
    val doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    val days = era * 146097 + doe - 719468
    return days * 86400 + num(11, 13) * 3600 + num(14, 16) * 60 + num(17, 19)
}

/** "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id". */
fun routeOf(method: String, path: String) = "$method ${RE_ID.replace(path.substringBefore('?'), "/:id")}"

/** Nearest rank on a sorted list. */
fun pct(sorted: IntArray, p: Int) = if (sorted.isEmpty()) 0 else sorted[(sorted.size - 1) * p / 100]
fun pct(sorted: LongArray, p: Int) = if (sorted.isEmpty()) 0L else sorted[(sorted.size - 1) * p / 100]

/** Runs scan on CHUNKS parts of the list at the same time, then merges the results in order. */
fun <T, P> inChunks(items: List<T>, all: P, scan: (List<T>) -> P, merge: P.(P) -> Unit): P {
    val size = maxOf((items.size + CHUNKS - 1) / CHUNKS, 1)
    items.chunked(size).parallelStream().map(scan).toList().forEach { all.merge(it) }
    return all
}

fun scanAccess(lines: List<String>, o: Options): AccessPart {
    val part = AccessPart()
    for (line in lines) {
        if (line.isEmpty()) continue
        part.lines++
        val a = try {
            JSON.readValue<Access>(line)
        } catch (e: JsonProcessingException) {
            part.bad++
            continue
        }
        when {
            !o.inRange(a.ts) -> part.skipped++
            !o.bots && RE_BOT.containsMatchIn(a.ua) -> part.bots++
            else -> try {
                part.add(a, parseTs(a.ts))
            } catch (e: IllegalArgumentException) {
                part.bad++
            }
        }
    }
    return part
}

fun readAccess(o: Options): AccessPart =
    inChunks(File(o.dir, "access.jsonl").readText().split('\n'), AccessPart(), { scanAccess(it, o) }, AccessPart::merge)

/** Some rows of app.csv: ts, host, service, level, message. */
fun scanApp(rows: List<Array<String>>, o: Options): AppPart {
    val part = AppPart()
    for (row in rows) {
        part.lines++
        if (row.size != 5) {
            part.bad++
            continue
        }
        if (!o.inRange(row[0])) continue
        part.levels.merge(row[2] to row[3], 1L, Long::plus)
        val msg = row[4]
        if (msg.startsWith("timeout")) {
            val c = RE_TIMEOUT.find(msg) ?: continue
            val ms = c.groupValues[1].toIntOrNull() ?: 0
            val t = part.timeouts.getOrPut(c.groupValues[2]) { TimeoutAcc() }
            t.count++
            t.totalMs += ms
            t.maxMs = maxOf(t.maxMs, ms)
        } else if (msg.startsWith("slow")) {
            val c = RE_SLOW.find(msg) ?: continue
            part.slow.getOrPut(c.groupValues[2]) { ArrayList() } += c.groupValues[1].toIntOrNull() ?: 0
        } else {
            val c = RE_LOGIN.find(msg) ?: continue
            val l = part.logins.getOrPut(c.groupValues[1]) { LoginAcc() }
            l.count++
            l.ips += c.groupValues[2]
        }
    }
    return part
}

fun readApp(o: Options): AppPart {
    val rows = File(o.dir, "app.csv").bufferedReader().use { r ->
        CSVFormat.RFC4180.builder().setHeader().setSkipHeaderRecord(true).get().parse(r).map { it.values() }
    }
    return inChunks(rows, AppPart(), { scanApp(it, o) }, AppPart::merge)
}

fun readUsers(path: File): Map<String, UserInfo> =
    DriverManager.getConnection("jdbc:sqlite:$path").use { db ->
        db.prepareStatement("select id, plan, country from users").executeQuery().use { rs ->
            buildMap { while (rs.next()) put(rs.getString(1), UserInfo(rs.getString(2), rs.getString(3))) }
        }
    }

fun routeRows(a: AccessPart, limit: Int): List<RouteOut> =
    a.routes.entries.parallelStream().map { (name, r) ->
        val lat = r.lat.toIntArray().apply { sort() }
        RouteOut(name, r.requests, r.errors, r.errors * 10000 / r.requests, pct(lat, 50), pct(lat, 90), pct(lat, 99), pct(lat, 100), r.bytes)
    }.toList().sortedWith(compareByDescending<RouteOut> { it.requests }.thenBy { it.route }).take(limit)

fun hourRows(a: AccessPart) = a.hours.map { (h, v) -> HourOut(h, v.requests, v.errors) }.sortedBy { it.hour }

fun statusRows(a: AccessPart) = a.status.map { (s, n) -> StatusOut(s, n) }.sortedBy { it.status }

fun infoOf(users: Map<String, UserInfo>, id: String) = users[id] ?: UserInfo("unknown", "unknown")

fun userRows(a: AccessPart, users: Map<String, UserInfo>, limit: Int) =
    a.users.entries.sortedWith(compareByDescending<Map.Entry<String, UserAcc>> { it.value.requests }.thenBy { it.key })
        .take(limit).map { (id, u) ->
            val info = infoOf(users, id)
            UserOut(id, u.requests, u.errors, u.latUs / u.requests, info.plan, info.country)
        }

fun planRows(a: AccessPart, users: Map<String, UserInfo>) =
    a.users.entries.groupBy { infoOf(users, it.key).plan }.toSortedMap().map { (plan, us) ->
        val requests = us.sumOf { it.value.requests }
        PlanOut(plan, us.size.toLong(), requests, us.sumOf { it.value.errors }, us.sumOf { it.value.latUs } / requests)
    }

fun countryRows(a: AccessPart, users: Map<String, UserInfo>, limit: Int) =
    a.users.entries.groupBy { infoOf(users, it.key).country }
        .map { (c, us) -> CountryOut(c, us.size.toLong(), us.sumOf { it.value.requests }) }
        .sortedWith(compareByDescending<CountryOut> { it.requests }.thenBy { it.country }).take(limit)

/** A session ends after SESSION_GAP seconds without a request. */
fun sessionRows(a: AccessPart): SessionOut {
    val all = a.users.values.parallelStream().flatMap { u ->
        val t = u.times.toLongArray().apply { sort() }
        val durs = ArrayList<Long>()
        var start = t[0]
        for (i in 1 until t.size) {
            if (t[i] - t[i - 1] > SESSION_GAP) {
                durs += t[i - 1] - start
                start = t[i]
            }
        }
        durs += t.last() - start
        durs.stream()
    }.toList().toLongArray().apply { sort() }
    val requests = a.users.values.sumOf { it.requests }
    val n = all.size.toLong()
    return SessionOut(n, a.users.size.toLong(), requests * 1000 / maxOf(n, 1), pct(all, 50), pct(all, 90), pct(all, 100))
}

fun timeoutRows(p: AppPart) =
    p.timeouts.map { (k, t) -> TimeoutOut(k, t.count, t.totalMs / t.count, t.maxMs) }
        .sortedWith(compareByDescending<TimeoutOut> { it.count }.thenBy { it.target })

fun loginRows(p: AppPart, limit: Int) =
    p.logins.map { (k, l) -> LoginOut(k, l.count, l.ips.size.toLong()) }
        .sortedWith(compareByDescending<LoginOut> { it.failures }.thenBy { it.user }).take(limit)

fun slowRows(p: AppPart) = p.slow.map { (k, v) ->
    val ms = v.toIntArray().apply { sort() }
    SlowOut(k, ms.size.toLong(), pct(ms, 50), pct(ms, 95), pct(ms, 100))
}.sortedBy { it.kind }

fun levelRows(p: AppPart) = p.levels.map { (k, n) -> LevelOut(k.first, k.second, n) }
    .sortedWith(compareBy<LevelOut> { it.service }.thenBy { it.level })

fun report(o: Options): Report {
    val a = readAccess(o)
    val app = readApp(o)
    val users = readUsers(File(o.dir, "users.db"))
    val summary = Summary(
        a.lines, a.bad, a.bots, a.skipped, a.routes.values.sumOf { it.requests }, app.lines, app.bad,
        a.users.size.toLong(), a.users.keys.count { it in users }.toLong(),
    )
    return Report(
        summary, statusRows(a), routeRows(a, o.routes), hourRows(a), userRows(a, users, o.top), planRows(a, users),
        countryRows(a, users, o.top), sessionRows(a), timeoutRows(app), loginRows(app, o.top), slowRows(app), levelRows(app),
    )
}

fun main(args: Array<String>) {
    try {
        val r = report(parseOptions(args.toList()))
        val pretty = DefaultPrettyPrinter(
            Separators.createDefaultInstance().withObjectFieldValueSpacing(Separators.Spacing.AFTER)
                .withArrayEmptySeparator("").withObjectEmptySeparator(""),
        ).apply { indentArraysWith(DefaultIndenter.SYSTEM_LINEFEED_INSTANCE) }
        println(JSON.writer(pretty).writeValueAsString(r))
    } catch (e: Exception) {
        if (e !is UsageError && e !is java.io.IOException && e !is java.sql.SQLException) throw e
        System.err.println("Error: ${e.message}")
        exitProcess(1)
    }
}
