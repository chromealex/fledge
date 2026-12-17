fn main() {
    let n = std::hint::black_box(50_000_000i32);
    let mut composite = vec![false; n as usize + 1];
    let mut count = 0i32;
    for i in 2..=n {
        if !composite[i as usize] {
            count += 1;
            let mut j = i as i64 * i as i64;
            while j <= n as i64 {
                composite[j as usize] = true;
                j += i as i64;
            }
        }
    }
    println!("{count}");
}
