// See walk.fdg. serde_json.
use serde_json::Value;

fn walk(v: &Value, n: &mut [u64; 6], bytes: &mut usize) {
    match v {
        Value::Object(m) => {
            n[0] += 1;
            for (k, x) in m {
                *bytes += k.len();
                walk(x, n, bytes);
            }
        }
        Value::Array(a) => {
            n[1] += 1;
            a.iter().for_each(|x| walk(x, n, bytes));
        }
        Value::String(s) => {
            n[2] += 1;
            *bytes += s.len();
        }
        Value::Number(_) => n[3] += 1,
        Value::Bool(_) => n[4] += 1,
        Value::Null => n[5] += 1,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let mut out = String::new();
    for _ in 0..a[2].parse().unwrap() {
        let (mut n, mut bytes) = ([0; 6], 0);
        walk(&serde_json::from_str(&text).unwrap(), &mut n, &mut bytes);
        out = n.iter().map(|x| format!("{x} ")).collect::<String>() + &bytes.to_string();
    }
    println!("{out}");
}
