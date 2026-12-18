// terminal workloads with the colored and strip-ansi-escapes crates; see term.fdg.
use colored::Colorize;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: i64 = a[2].parse().unwrap();
    colored::control::set_override(true);
    let mut total = 0usize;
    for i in 0..n {
        if a[1] == "style" {
            let s = format!("{} {}", format!("item {i}").bold().green(), i.to_string().on_blue());
            total += strip_ansi_escapes::strip(s.as_bytes()).len();
        } else {
            let part = if n > 0 { (i as f64 / n as f64).min(1.0) } else { 0.0 };
            let full = (part * 40.0) as usize;
            let bar: String = (0..40).map(|k| if k < full { '=' } else { ' ' }).collect();
            total += format!("[{bar}] {:>3}%", (part * 100.0) as i64).len();
        }
    }
    println!("{total}");
}
