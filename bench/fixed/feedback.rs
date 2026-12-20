// Q32.32 feedback. Both the product and the sum saturate separately.
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let steps: i32 = a[1].parse().unwrap();
    let gain: i64 = a[2].parse().unwrap();
    let mut x: i64 = a[3].parse().unwrap();
    let mut checksum = 0;
    for i in 0..steps {
        let drive = (i64::from(i) * 3571 & 4294967295) - 2147483648;
        let product = (i128::from(x) * i128::from(gain) / 4294967296)
            .clamp(i64::MIN.into(), i64::MAX.into()) as i64;
        x = product.saturating_add(drive);
        checksum ^= x;
    }
    println!("{x}\n{checksum}");
}
