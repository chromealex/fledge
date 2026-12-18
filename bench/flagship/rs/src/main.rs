//! logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
//! and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
//! plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//!
//!   logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//!
//! DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::sync::LazyLock;

type Res<T> = Result<T, Box<dyn Error>>;

static RE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/\d+").unwrap());
static RE_BOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)bot|crawler|spider").unwrap());
static RE_TIMEOUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"timeout after (\d+)ms calling ([\w.-]+)").unwrap());
static RE_LOGIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)login failed for user (u\d+) from (\d{1,3}(?:\.\d{1,3}){3})").unwrap()
});
static RE_SLOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"slow query \((\d+) ms\): (SELECT|UPDATE|INSERT|DELETE)").unwrap()
});
const SESSION_GAP: i64 = 1800;
const CHUNKS: usize = 64;

#[derive(Debug, Clone)]
struct Options {
    dir: String,
    since: String,
    until: String,
    top: usize,
    routes: usize,
    bots: bool,
}

/// One line of access.jsonl; other keys of the line are skipped.
#[derive(Deserialize)]
struct Access {
    ts: String,
    #[allow(dead_code)]
    host: String,
    method: String,
    path: String,
    status: i32,
    latency_ms: f64,
    bytes: i64,
    user: String,
    ua: String,
}

#[derive(Default)]
struct RouteAcc {
    requests: i64,
    errors: i64,
    bytes: i64,
    lat: Vec<i32>,
}

#[derive(Default)]
struct HourAcc {
    requests: i64,
    errors: i64,
}

#[derive(Default)]
struct UserAcc {
    requests: i64,
    errors: i64,
    lat_us: i64,
    times: Vec<i64>,
}

/// What one chunk of access lines adds up to.
#[derive(Default)]
struct AccessPart {
    lines: i64,
    bad: i64,
    bots: i64,
    skipped: i64,
    routes: HashMap<String, RouteAcc>,
    hours: HashMap<String, HourAcc>,
    status: HashMap<i32, i64>,
    users: HashMap<String, UserAcc>,
}

#[derive(Default)]
struct TimeoutAcc {
    count: i64,
    total_ms: i64,
    max_ms: i32,
}

#[derive(Default)]
struct LoginAcc {
    count: i64,
    ips: HashSet<String>,
}

#[derive(Default)]
struct AppPart {
    lines: i64,
    bad: i64,
    levels: BTreeMap<(String, String), i64>,
    timeouts: HashMap<String, TimeoutAcc>,
    logins: HashMap<String, LoginAcc>,
    slow: HashMap<String, Vec<i32>>,
}

struct UserInfo {
    plan: String,
    country: String,
}

#[derive(Serialize)]
struct Summary {
    access_lines: i64,
    bad_access_lines: i64,
    bot_requests: i64,
    filtered_out: i64,
    requests: i64,
    app_lines: i64,
    bad_app_lines: i64,
    users_seen: i64,
    users_in_db: i64,
}

#[derive(Serialize)]
struct StatusOut {
    status: i32,
    count: i64,
}

#[derive(Serialize)]
struct RouteOut {
    route: String,
    requests: i64,
    errors: i64,
    error_bp: i64,
    p50_us: i32,
    p90_us: i32,
    p99_us: i32,
    max_us: i32,
    bytes: i64,
}

#[derive(Serialize)]
struct HourOut {
    hour: String,
    requests: i64,
    errors: i64,
}

#[derive(Serialize)]
struct UserOut {
    user: String,
    requests: i64,
    errors: i64,
    avg_latency_us: i64,
    plan: String,
    country: String,
}

#[derive(Serialize, Default)]
struct PlanOut {
    plan: String,
    users: i64,
    requests: i64,
    errors: i64,
    avg_latency_us: i64,
}

#[derive(Serialize, Default)]
struct CountryOut {
    country: String,
    users: i64,
    requests: i64,
}

#[derive(Serialize)]
struct SessionOut {
    sessions: i64,
    users: i64,
    requests_per_session_x1000: i64,
    p50_duration_s: i64,
    p90_duration_s: i64,
    max_duration_s: i64,
}

#[derive(Serialize)]
struct TimeoutOut {
    target: String,
    count: i64,
    avg_ms: i64,
    max_ms: i32,
}

#[derive(Serialize)]
struct LoginOut {
    user: String,
    failures: i64,
    ips: i64,
}

#[derive(Serialize)]
struct SlowOut {
    kind: String,
    count: i64,
    p50_ms: i32,
    p95_ms: i32,
    max_ms: i32,
}

#[derive(Serialize)]
struct LevelOut {
    service: String,
    level: String,
    count: i64,
}

#[derive(Serialize)]
struct Report {
    summary: Summary,
    status: Vec<StatusOut>,
    routes: Vec<RouteOut>,
    hours: Vec<HourOut>,
    top_users: Vec<UserOut>,
    plans: Vec<PlanOut>,
    countries: Vec<CountryOut>,
    sessions: SessionOut,
    timeouts: Vec<TimeoutOut>,
    failed_logins: Vec<LoginOut>,
    slow_queries: Vec<SlowOut>,
    levels: Vec<LevelOut>,
}

const USAGE: &str = "usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

  DIR        folder with access.jsonl, app.csv and users.db
  --since    only requests at or after this time prefix, e.g. 2026-03-14T06
  --until    only requests before this time prefix
  --top      rows in the top lists (10)
  --routes   rows in the route list (15)
  --bots     keep requests of crawlers";

fn parse_options(words: &[String]) -> Res<Options> {
    let mut o = Options {
        dir: String::new(),
        since: String::new(),
        until: String::new(),
        top: 10,
        routes: 15,
        bots: false,
    };
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut value = |name: &str| -> Res<String> {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value").into())
        };
        match w.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--since" => o.since = value("--since")?,
            "--until" => o.until = value("--until")?,
            "--top" => {
                o.top = value("--top")?
                    .parse()
                    .map_err(|_| "--top takes a number")?
            }
            "--routes" => {
                o.routes = value("--routes")?
                    .parse()
                    .map_err(|_| "--routes takes a number")?
            }
            "--bots" => o.bots = true,
            s if s.starts_with('-') => return Err(format!("unknown option {s}\n{USAGE}").into()),
            s if o.dir.is_empty() => o.dir = s.to_string(),
            s => return Err(format!("unexpected argument {s}\n{USAGE}").into()),
        }
    }
    if o.dir.is_empty() {
        return Err(USAGE.into());
    }
    Ok(o)
}

/// Seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant).
fn parse_ts(ts: &str) -> Res<i64> {
    let b = ts.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[10] != b'T' {
        return Err(format!("bad time: {ts}").into());
    }
    let num = |a: usize, z: usize| -> Res<i64> { Ok(ts[a..z].parse::<i64>()?) };
    let (mut y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if m <= 2 {
        y -= 1;
    }
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Ok(days * 86400 + num(11, 13)? * 3600 + num(14, 16)? * 60 + num(17, 19)?)
}

/// "GET /api/v1/users/42?x=1" becomes "GET /api/v1/users/:id".
fn route_of(method: &str, path: &str) -> String {
    let base = path.split_once('?').map_or(path, |(b, _)| b);
    format!("{method} {}", RE_ID.replace_all(base, "/:id"))
}

/// Nearest rank on a sorted slice.
fn pct<T: Copy + Default>(sorted: &[T], p: usize) -> T {
    if sorted.is_empty() {
        return T::default();
    }
    sorted[(sorted.len() - 1) * p / 100]
}

fn in_range(ts: &str, o: &Options) -> bool {
    !(!o.since.is_empty() && ts < o.since.as_str() || !o.until.is_empty() && ts >= o.until.as_str())
}

impl AccessPart {
    fn add(&mut self, a: &Access, secs: i64) {
        let err = a.status >= 500;
        let us = (a.latency_ms * 1000.0 + 0.5) as i32;
        let r = self.routes.entry(route_of(&a.method, &a.path)).or_default();
        r.requests += 1;
        r.bytes += a.bytes;
        r.lat.push(us);
        let h = self.hours.entry(a.ts[..13].to_string()).or_default();
        h.requests += 1;
        *self.status.entry(a.status).or_default() += 1;
        if a.user != "-" {
            let u = self.users.entry(a.user.clone()).or_default();
            u.requests += 1;
            u.lat_us += us as i64;
            u.times.push(secs);
            if err {
                u.errors += 1;
            }
        }
        if err {
            r.errors += 1;
            h.errors += 1;
        }
    }

    fn merge(mut self, p: AccessPart) -> AccessPart {
        self.lines += p.lines;
        self.bad += p.bad;
        self.bots += p.bots;
        self.skipped += p.skipped;
        for (k, r) in p.routes {
            let t = self.routes.entry(k).or_default();
            t.requests += r.requests;
            t.errors += r.errors;
            t.bytes += r.bytes;
            t.lat.extend(r.lat);
        }
        for (k, h) in p.hours {
            let t = self.hours.entry(k).or_default();
            t.requests += h.requests;
            t.errors += h.errors;
        }
        for (k, n) in p.status {
            *self.status.entry(k).or_default() += n;
        }
        for (k, u) in p.users {
            let t = self.users.entry(k).or_default();
            t.requests += u.requests;
            t.errors += u.errors;
            t.lat_us += u.lat_us;
            t.times.extend(u.times);
        }
        self
    }
}

/// Some lines of access.jsonl.
fn scan_access(lines: &[&str], o: &Options) -> AccessPart {
    let mut part = AccessPart::default();
    for line in lines.iter().filter(|l| !l.is_empty()) {
        part.lines += 1;
        let Ok(a) = serde_json::from_str::<Access>(line) else {
            part.bad += 1;
            continue;
        };
        if !in_range(&a.ts, o) {
            part.skipped += 1;
            continue;
        }
        if !o.bots && RE_BOT.is_match(&a.ua) {
            part.bots += 1;
            continue;
        }
        match parse_ts(&a.ts) {
            Ok(secs) => part.add(&a, secs),
            Err(_) => part.bad += 1,
        }
    }
    part
}

fn read_access(o: &Options) -> Res<AccessPart> {
    let path = format!("{}/access.jsonl", o.dir);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let lines: Vec<&str> = text.split('\n').collect();
    let chunk = lines.len().div_ceil(CHUNKS).max(1);
    Ok(lines
        .par_chunks(chunk)
        .map(|c| scan_access(c, o))
        .reduce(AccessPart::default, AccessPart::merge))
}

impl AppPart {
    fn merge(mut self, p: AppPart) -> AppPart {
        self.lines += p.lines;
        self.bad += p.bad;
        for (k, n) in p.levels {
            *self.levels.entry(k).or_default() += n;
        }
        for (k, t) in p.timeouts {
            let a = self.timeouts.entry(k).or_default();
            a.count += t.count;
            a.total_ms += t.total_ms;
            a.max_ms = a.max_ms.max(t.max_ms);
        }
        for (k, l) in p.logins {
            let a = self.logins.entry(k).or_default();
            a.count += l.count;
            a.ips.extend(l.ips);
        }
        for (k, v) in p.slow {
            self.slow.entry(k).or_default().extend(v);
        }
        self
    }
}

/// Some rows of app.csv: ts, host, service, level, message.
fn scan_app(rows: &[csv::StringRecord], o: &Options) -> AppPart {
    let mut part = AppPart::default();
    for row in rows {
        part.lines += 1;
        if row.len() != 5 {
            part.bad += 1;
            continue;
        }
        if !in_range(&row[0], o) {
            continue;
        }
        *part
            .levels
            .entry((row[2].to_string(), row[3].to_string()))
            .or_default() += 1;
        let msg = &row[4];
        if msg.starts_with("timeout") {
            if let Some(c) = RE_TIMEOUT.captures(msg) {
                let ms: i32 = c[1].parse().unwrap_or(0);
                let t = part.timeouts.entry(c[2].to_string()).or_default();
                t.count += 1;
                t.total_ms += ms as i64;
                t.max_ms = t.max_ms.max(ms);
            }
        } else if msg.starts_with("slow") {
            if let Some(c) = RE_SLOW.captures(msg) {
                let ms: i32 = c[1].parse().unwrap_or(0);
                part.slow.entry(c[2].to_string()).or_default().push(ms);
            }
        } else if let Some(c) = RE_LOGIN.captures(msg) {
            let l = part.logins.entry(c[1].to_string()).or_default();
            l.count += 1;
            l.ips.insert(c[2].to_string());
        }
    }
    part
}

fn read_app(o: &Options) -> Res<AppPart> {
    let path = format!("{}/app.csv", o.dir);
    let mut rd = csv::ReaderBuilder::new().flexible(true).from_path(&path)?;
    let rows = rd.records().collect::<Result<Vec<_>, _>>()?;
    let chunk = rows.len().div_ceil(CHUNKS).max(1);
    Ok(rows
        .par_chunks(chunk)
        .map(|c| scan_app(c, o))
        .reduce(AppPart::default, AppPart::merge))
}

fn read_users(path: &str) -> Res<HashMap<String, UserInfo>> {
    let db = rusqlite::Connection::open(path)?;
    let mut st = db.prepare("select id, plan, country from users")?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get(0)?,
            UserInfo {
                plan: r.get(1)?,
                country: r.get(2)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn route_rows(a: &AccessPart, limit: usize) -> Vec<RouteOut> {
    let mut out: Vec<RouteOut> = a
        .routes
        .par_iter()
        .map(|(name, r)| {
            let mut lat = r.lat.clone();
            lat.sort_unstable();
            RouteOut {
                route: name.clone(),
                requests: r.requests,
                errors: r.errors,
                error_bp: r.errors * 10000 / r.requests,
                p50_us: pct(&lat, 50),
                p90_us: pct(&lat, 90),
                p99_us: pct(&lat, 99),
                max_us: pct(&lat, 100),
                bytes: r.bytes,
            }
        })
        .collect();
    out.sort_by(|x, y| {
        y.requests
            .cmp(&x.requests)
            .then_with(|| x.route.cmp(&y.route))
    });
    out.truncate(limit);
    out
}

fn hour_rows(a: &AccessPart) -> Vec<HourOut> {
    let mut out: Vec<HourOut> = a
        .hours
        .iter()
        .map(|(h, v)| HourOut {
            hour: h.clone(),
            requests: v.requests,
            errors: v.errors,
        })
        .collect();
    out.sort_by(|x, y| x.hour.cmp(&y.hour));
    out
}

fn status_rows(a: &AccessPart) -> Vec<StatusOut> {
    let mut out: Vec<StatusOut> = a
        .status
        .iter()
        .map(|(&status, &count)| StatusOut { status, count })
        .collect();
    out.sort_by_key(|s| s.status);
    out
}

fn info_of<'a>(users: &'a HashMap<String, UserInfo>, id: &str) -> (&'a str, &'a str) {
    users.get(id).map_or(("unknown", "unknown"), |u| {
        (u.plan.as_str(), u.country.as_str())
    })
}

fn user_rows(a: &AccessPart, users: &HashMap<String, UserInfo>, limit: usize) -> Vec<UserOut> {
    let mut ids: Vec<(&String, &UserAcc)> = a.users.iter().collect();
    ids.sort_by(|x, y| y.1.requests.cmp(&x.1.requests).then_with(|| x.0.cmp(y.0)));
    ids.iter()
        .take(limit)
        .map(|(id, u)| {
            let (plan, country) = info_of(users, id);
            UserOut {
                user: id.to_string(),
                requests: u.requests,
                errors: u.errors,
                avg_latency_us: u.lat_us / u.requests,
                plan: plan.to_string(),
                country: country.to_string(),
            }
        })
        .collect()
}

fn plan_rows(a: &AccessPart, users: &HashMap<String, UserInfo>) -> Vec<PlanOut> {
    let mut plans: BTreeMap<&str, (PlanOut, i64)> = BTreeMap::new();
    for (id, u) in &a.users {
        let plan = info_of(users, id).0;
        let (p, lat) = plans.entry(plan).or_insert_with(|| {
            (
                PlanOut {
                    plan: plan.to_string(),
                    ..Default::default()
                },
                0,
            )
        });
        p.users += 1;
        p.requests += u.requests;
        p.errors += u.errors;
        *lat += u.lat_us;
    }
    plans
        .into_values()
        .map(|(mut p, lat)| {
            p.avg_latency_us = lat / p.requests;
            p
        })
        .collect()
}

fn country_rows(
    a: &AccessPart,
    users: &HashMap<String, UserInfo>,
    limit: usize,
) -> Vec<CountryOut> {
    let mut by: HashMap<&str, CountryOut> = HashMap::new();
    for (id, u) in &a.users {
        let c = info_of(users, id).1;
        let e = by.entry(c).or_insert_with(|| CountryOut {
            country: c.to_string(),
            ..Default::default()
        });
        e.users += 1;
        e.requests += u.requests;
    }
    let mut out: Vec<CountryOut> = by.into_values().collect();
    out.sort_by(|x, y| {
        y.requests
            .cmp(&x.requests)
            .then_with(|| x.country.cmp(&y.country))
    });
    out.truncate(limit);
    out
}

/// A session ends after SESSION_GAP seconds without a request.
fn session_rows(a: &AccessPart) -> SessionOut {
    let mut all: Vec<i64> = a
        .users
        .par_iter()
        .flat_map_iter(|(_, u)| {
            let mut t = u.times.clone();
            t.sort_unstable();
            let mut durs = Vec::new();
            let mut start = t[0];
            for w in t.windows(2) {
                if w[1] - w[0] > SESSION_GAP {
                    durs.push(w[0] - start);
                    start = w[1];
                }
            }
            durs.push(t[t.len() - 1] - start);
            durs
        })
        .collect();
    all.sort_unstable();
    let requests: i64 = a.users.values().map(|u| u.requests).sum();
    let n = all.len() as i64;
    SessionOut {
        sessions: n,
        users: a.users.len() as i64,
        requests_per_session_x1000: requests * 1000 / n.max(1),
        p50_duration_s: pct(&all, 50),
        p90_duration_s: pct(&all, 90),
        max_duration_s: pct(&all, 100),
    }
}

fn timeout_rows(p: &AppPart) -> Vec<TimeoutOut> {
    let mut out: Vec<TimeoutOut> = p
        .timeouts
        .iter()
        .map(|(k, t)| TimeoutOut {
            target: k.clone(),
            count: t.count,
            avg_ms: t.total_ms / t.count,
            max_ms: t.max_ms,
        })
        .collect();
    out.sort_by(|x, y| y.count.cmp(&x.count).then_with(|| x.target.cmp(&y.target)));
    out
}

fn login_rows(p: &AppPart, limit: usize) -> Vec<LoginOut> {
    let mut out: Vec<LoginOut> = p
        .logins
        .iter()
        .map(|(k, l)| LoginOut {
            user: k.clone(),
            failures: l.count,
            ips: l.ips.len() as i64,
        })
        .collect();
    out.sort_by(|x, y| {
        y.failures
            .cmp(&x.failures)
            .then_with(|| x.user.cmp(&y.user))
    });
    out.truncate(limit);
    out
}

fn slow_rows(p: &AppPart) -> Vec<SlowOut> {
    let mut out: Vec<SlowOut> = p
        .slow
        .iter()
        .map(|(k, v)| {
            let mut ms = v.clone();
            ms.sort_unstable();
            SlowOut {
                kind: k.clone(),
                count: ms.len() as i64,
                p50_ms: pct(&ms, 50),
                p95_ms: pct(&ms, 95),
                max_ms: pct(&ms, 100),
            }
        })
        .collect();
    out.sort_by(|x, y| x.kind.cmp(&y.kind));
    out
}

fn level_rows(p: &AppPart) -> Vec<LevelOut> {
    p.levels
        .iter()
        .map(|((service, level), &count)| LevelOut {
            service: service.clone(),
            level: level.clone(),
            count,
        })
        .collect()
}

fn report(o: &Options) -> Res<Report> {
    let a = read_access(o)?;
    let app = read_app(o)?;
    let users = read_users(&format!("{}/users.db", o.dir))?;
    let summary = Summary {
        access_lines: a.lines,
        bad_access_lines: a.bad,
        bot_requests: a.bots,
        filtered_out: a.skipped,
        requests: a.routes.values().map(|r| r.requests).sum(),
        app_lines: app.lines,
        bad_app_lines: app.bad,
        users_seen: a.users.len() as i64,
        users_in_db: a.users.keys().filter(|id| users.contains_key(*id)).count() as i64,
    };
    Ok(Report {
        summary,
        status: status_rows(&a),
        routes: route_rows(&a, o.routes),
        hours: hour_rows(&a),
        top_users: user_rows(&a, &users, o.top),
        plans: plan_rows(&a, &users),
        countries: country_rows(&a, &users, o.top),
        sessions: session_rows(&a),
        timeouts: timeout_rows(&app),
        failed_logins: login_rows(&app, o.top),
        slow_queries: slow_rows(&app),
        levels: level_rows(&app),
    })
}

fn main() -> Res<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let o = parse_options(&words)?;
    println!("{}", serde_json::to_string_pretty(&report(&o)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(parse_ts("1970-01-01T00:00:00Z").unwrap(), 0);
        assert_eq!(parse_ts("2026-03-14T00:00:00Z").unwrap(), 1773446400);
        assert_eq!(parse_ts("2024-02-29T23:59:59Z").unwrap(), 1709251199);
        assert!(parse_ts("garbage").is_err());
    }

    #[test]
    fn routes() {
        assert_eq!(
            route_of("GET", "/api/v1/users/42?x=1"),
            "GET /api/v1/users/:id"
        );
        assert_eq!(
            route_of("PUT", "/cart/7/items/9"),
            "PUT /cart/:id/items/:id"
        );
        assert_eq!(route_of("GET", "/"), "GET /");
    }

    #[test]
    fn percentiles() {
        assert_eq!(pct::<i32>(&[], 50), 0);
        assert_eq!(pct(&[5], 99), 5);
        assert_eq!(pct(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 50), 5);
        assert_eq!(pct(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 100), 10);
    }
}
