fn fib(n: i32) -> i32 {
    if n < 2 { n } else { fib(n-1) + fib(n-2) }
}

fn quick(a: &mut [f64], lo: i32, hi: i32) {
    let (mut i, mut j) = (lo, hi);
    let pivot = a[((lo+hi)/2) as usize];
    while i <= j {
        while a[i as usize] < pivot { i += 1; }
        while a[j as usize] > pivot { j -= 1; }
        if i <= j {
            a.swap(i as usize, j as usize);
            i += 1;
            j -= 1;
        }
    }
    if lo < j { quick(a, lo, j); }
    if i < hi { quick(a, i, hi); }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let n: i32 = args[2].parse().unwrap();
    let rounds: i32 = args[3].parse().unwrap();
    match args[1].as_str() {
        "iteration_pi_sum" => {
            let (mut last, mut total) = (1.0, 0.0);
            for _ in 0..rounds {
                let stop = n + last as i32;
                last = 0.0;
                for i in 1..stop {
                    let k = i as f64;
                    last += 1.0 / (k*k);
                }
                total += last;
            }
            println!("{total}");
        }
        "recursion_fibonacci" => {
            let (mut last, mut total) = (0, 0);
            for _ in 0..rounds {
                last = fib(n + last%5);
                total += last;
            }
            println!("{total}");
        }
        _ => {
            let mut a = vec![0.0; n as usize];
            let (mut seed, mut digest) = (17i64, 0i64);
            for _ in 0..rounds {
                for x in &mut a {
                    seed = seed * 48271 % 2147483647;
                    *x = seed as f64 / 2147483648.0;
                }
                quick(&mut a, 0, n-1);
                for (i, x) in a.iter().enumerate() {
                    digest += (x * 2147483648.0) as i64 * (i as i64 + 1);
                }
                digest %= 2147483647;
            }
            println!("{digest}");
        }
    }
}
