// Declares 8 options and makes the --help text, 20,000 times (clap with derive); prints how many texts name --verbose.
use clap::{CommandFactory, Parser};

/// a tool with options
#[derive(Parser)]
#[command(name = "tool")]
#[allow(dead_code)]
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
    let mut n = 0;
    for _ in 0..20000 {
        if Args::command().render_help().to_string().contains("--verbose") {
            n += 1;
        }
    }
    println!("{n}");
}
