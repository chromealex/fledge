use std::collections::VecDeque;
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let lines: Vec<&[u8]> = text.split('\n').map(|l| l.as_bytes()).collect();
    let wh: Vec<usize> = std::str::from_utf8(lines[0]).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
    let (w, h) = (wh[0], wh[1]);
    let g = &lines[1..1 + h];
    let mut dist = vec![-1i64; w * h];
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if g[y][x] == b'S' {
                dist[y * w + x] = 0;
                q.push_back((x, y));
            }
        }
    }
    let mut answer = -1;
    while let Some((x, y)) = q.pop_front() {
        if g[y][x] == b'E' {
            answer = dist[y * w + x];
            break;
        }
        let d = dist[y * w + x];
        let mut go = |nx: usize, ny: usize| {
            if nx < w && ny < h && g[ny][nx] != b'#' && dist[ny * w + nx] < 0 {
                dist[ny * w + nx] = d + 1;
                q.push_back((nx, ny));
            }
        };
        go(x + 1, y);
        go(x.wrapping_sub(1), y);
        go(x, y + 1);
        go(x, y.wrapping_sub(1));
    }
    println!("{}", answer);
}
