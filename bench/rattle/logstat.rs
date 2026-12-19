// Reads a small access log (status, bytes, latency in ms per line) and prints a summary.
const LOG: &str = "200 512 35\n404 128 12\n200 2048 120\n500 64 950\n200 1024 48\n301 0 5\nbad line\n200 4096 210\n503 32 1200\n200 256 22\n404 96 9\n200 768 61\n";

struct Stat {
    lines: i32,
    bad: i32,
    errors: i32,
    bytes: i64,
    max_ms: i32,
}

fn parse_num(text: &str) -> Result<i32, String> {
    text.parse().map_err(|_| format!("bad number: {text}"))
}

fn add_line(stat: &mut Stat, status: i32, bytes: i32, ms: i32) {
    stat.lines += 1;
    if status >= 500 {
        stat.errors += 1;
    }
    stat.bytes += bytes as i64;
    if ms > stat.max_ms {
        stat.max_ms = ms;
    }
}

fn pct(sorted: &[i32], p: usize) -> i32 {
    if sorted.len() == 0 {
        return 0;
    }
    sorted[(sorted.len() - 1) * p / 100]
}

fn main() {
    let mut stat = Stat { lines: 0, bad: 0, errors: 0, bytes: 0, max_ms: 0 };
    let mut times = Vec::new();
    for line in LOG.trim().split('\n') {
        let f: Vec<&str> = line.split(' ').collect();
        if f.len() != 3 {
            stat.bad += 1;
            continue;
        }
        let status = parse_num(f[0]).unwrap_or(-1);
        let bytes = parse_num(f[1]).unwrap_or(-1);
        let ms = parse_num(f[2]).unwrap_or(-1);
        if status < 0 || bytes < 0 || ms < 0 {
            stat.bad += 1;
        } else {
            add_line(&mut stat, status, bytes, ms);
            times.push(ms);
        }
    }
    times.sort();
    println!("lines {}", stat.lines);
    println!("bad {}", stat.bad);
    println!("errors {}", stat.errors);
    println!("bytes {}", stat.bytes);
    println!("max_ms {}", stat.max_ms);
    println!("p50 {}", pct(&times, 50));
    println!("p90 {}", pct(&times, 90));
}
