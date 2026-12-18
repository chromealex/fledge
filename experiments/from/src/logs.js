// Access log analyzer: parses lines, groups by status and path, finds slow requests and busy minutes.
const LOG = `
2024-03-01T10:00:01 GET /index.html 200 12ms
2024-03-01T10:00:02 GET /api/users 200 48ms
2024-03-01T10:00:02 POST /api/users 201 95ms
2024-03-01T10:00:05 GET /missing 404 3ms
2024-03-01T10:01:10 GET /api/users 500 1203ms
2024-03-01T10:01:11 GET /index.html 200 10ms
broken line here
2024-03-01T10:01:30 DELETE /api/users/7 204 33ms
2024-03-01T10:02:00 GET /api/orders 200 250ms
2024-03-01T10:02:01 GET /api/orders 200 310ms
2024-03-01T10:02:02 GET /api/orders 503 2001ms
2024-03-01T10:02:03 GET /index.html 304 2ms
`;

class Request {
  constructor(time, method, path, status, ms) {
    this.time = time;
    this.method = method;
    this.path = path;
    this.status = status;
    this.ms = ms;
  }
  minute() {
    return this.time.slice(11, 16);
  }
  isError() {
    return this.status >= 500;
  }
}

function parse(line) {
  const parts = line.trim().split(" ");
  if (parts.length !== 5) {
    throw new Error(`bad line: "${line.trim()}"`);
  }
  const [time, method, path, status, dur] = parts;
  if (!dur.endsWith("ms")) {
    throw new Error(`bad duration: ${dur}`);
  }
  return new Request(time, method, path, parseInt(status), parseInt(dur.slice(0, -2)));
}

function percentile(values, p) {
  const sorted = [...values].sort((a, b) => a - b);
  const i = Math.min(sorted.length - 1, Math.floor((sorted.length * p) / 100));
  return sorted[i];
}

function main() {
  const requests = [];
  const problems = [];
  for (const line of LOG.split("\n")) {
    if (line.trim() === "") continue;
    try {
      requests.push(parse(line));
    } catch (e) {
      problems.push(e.message);
    }
  }
  console.log(`parsed ${requests.length} requests, ${problems.length} problems`);
  problems.forEach((p) => console.log("  " + p));

  const byStatus = new Map();
  for (const r of requests) {
    const group = Math.floor(r.status / 100) + "xx";
    byStatus.set(group, (byStatus.get(group) || 0) + 1);
  }
  const groups = [...byStatus.keys()].sort();
  console.log("status: " + groups.map((g) => `${g}=${byStatus.get(g)}`).join(" "));

  const byPath = {};
  for (const r of requests) {
    if (!byPath[r.path]) byPath[r.path] = { count: 0, total: 0, errors: 0 };
    const s = byPath[r.path];
    s.count++;
    s.total += r.ms;
    if (r.isError()) s.errors++;
  }
  const paths = Object.keys(byPath).sort((a, b) => byPath[b].count - byPath[a].count || a.localeCompare(b));
  for (const p of paths) {
    const s = byPath[p];
    const avg = Math.round(s.total / s.count);
    console.log(`${p.padEnd(14)} n=${s.count} avg=${avg}ms` + (s.errors > 0 ? ` errors=${s.errors}` : ""));
  }

  const slow = requests.filter((r) => r.ms > 200).map((r) => `${r.method} ${r.path} (${r.ms}ms)`);
  console.log("slow: " + slow.join(", "));

  const perMinute = {};
  requests.forEach((r) => (perMinute[r.minute()] = (perMinute[r.minute()] || 0) + 1));
  let busiest = null;
  for (const [m, n] of Object.entries(perMinute)) {
    if (busiest === null || n > perMinute[busiest]) busiest = m;
  }
  console.log(`busiest minute: ${busiest} with ${perMinute[busiest]} requests`);
  const times = requests.map((r) => r.ms);
  console.log(`p50=${percentile(times, 50)}ms p90=${percentile(times, 90)}ms max=${Math.max(...times)}ms`);
  const errorRate = (requests.filter((r) => r.isError()).length * 100) / requests.length;
  console.log(`error rate: ${errorRate.toFixed(1)}%`);
}

main();
