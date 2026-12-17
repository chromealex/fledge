// Parses 100,000 command lines against 8 options (clap with derive); prints a checksum of what it found.
use clap::Parser;

/// a tool with options
#[derive(Parser)]
#[command(name = "tool")]
struct Args {
    /// say more
    #[arg(short, long)]
    verbose: bool,
    /// overwrite files
    #[arg(short, long)]
    force: bool,
    /// change nothing
    #[arg(short = 'n', long)]
    dry_run: bool,
    /// where to write
    #[arg(short, long, default_value = "out.txt")]
    output: String,
    /// jobs at once
    #[arg(short, long, default_value_t = 4)]
    jobs: i64,
    /// log level
    #[arg(short, long, default_value = "info")]
    level: String,
    /// file to read
    input: String,
    /// more files
    more: Vec<String>,
}

fn main() {
    let mut sum = 0;
    for i in 0..100000i64 {
        let mut words = vec!["tool".to_string(), "-v".into(), "--output".into(), format!("o{}.txt", i % 10), "-j".into(), (i % 8).to_string(), "in.txt".into()];
        if i % 2 == 0 {
            words.extend(["--force".into(), "--level=debug".into(), "extra.txt".into()]);
        }
        let a = Args::try_parse_from(words).unwrap();
        sum += a.output.len() as i64 + a.jobs + a.level.len() as i64 + a.more.len() as i64 + 1 + a.force as i64 + a.verbose as i64;
    }
    println!("{sum}");
}
