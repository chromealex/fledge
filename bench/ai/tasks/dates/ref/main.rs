use std::io::{self, BufRead};

const MONTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days(date: &str) -> i64 {
    let p: Vec<i64> = date.split('-').map(|x| x.parse().unwrap()).collect();
    let (y, m, d) = (p[0], p[1], p[2]);
    let mut n = 0;
    for year in 1..y {
        n += if leap(year) { 366 } else { 365 };
    }
    for month in 1..m {
        n += MONTHS[(month - 1) as usize];
        if month == 2 && leap(y) {
            n += 1;
        }
    }
    n + d - 1
}

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let ds: Vec<&str> = line.split_whitespace().collect();
        println!("{}", days(ds[1]) - days(ds[0]));
    }
}
