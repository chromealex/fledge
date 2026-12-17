// Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
fn main() {
    let n = 4_000_000u32;
    let mut data: Vec<u8> = Vec::new();
    for i in 0..n {
        data.extend_from_slice(&i.wrapping_mul(2654435761).to_le_bytes());
        data.extend_from_slice(&(i as f64 * 0.5).to_be_bytes());
    }
    let mut ints: i64 = 0;
    let mut floats = 0.0f64;
    for k in 0..n as usize {
        let at = k * 12;
        ints += u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as i64;
        floats += f64::from_be_bytes(data[at + 4..at + 12].try_into().unwrap());
    }
    println!("{}", data.len());
    println!("{}", ints);
    println!("{}", floats as i64);
}
