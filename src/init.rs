//! `fledge init [DIR]`: a small program to start from. Writes nothing when one of its files is already there.
use crate::diag::esc;
use std::io::Write;
use std::path::Path;

const MAIN: &str = r#"fn greeting(name: str) -> str {
	return $"Hello, {name}!"
}

test "greets by name" {
	assert greeting("Ada")=="Hello, Ada!"
}

fn main() {
	print(greeting("world"))
}
"#;
const IGNORE: &str = "/main\n/main.exe\n/main.wasm\n/main.mjs\n/main.dSYM/\n";

/// A package name made from the name of the folder.
fn name_of(dir: &Path) -> String {
    let full = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let n = full.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
    let n: String = n.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let n = n.trim_start_matches(|c: char| !c.is_ascii_lowercase());
    if crate::pkg::is_name(n) { n.to_string() } else { "app".into() }
}

pub fn cli(args: &[String]) -> i32 {
    let dir = match args {
        [] => ".",
        [d] if !d.starts_with('-') => d.as_str(),
        _ => crate::die("usage: fledge init [DIR]".into()),
    };
    let dir = Path::new(dir);
    let show = |f: &str| if dir == Path::new(".") { f.to_string() } else { dir.join(f).to_string_lossy().replace('\\', "/") };
    // symlink_metadata: a broken link is there too
    let there: Vec<String> = ["fledge.toml", "main.fdg"].iter().filter(|f| dir.join(f).symlink_metadata().is_ok()).map(|f| show(f)).collect();
    if !there.is_empty() {
        crate::die(format!("{} already there; init changes no files, so nothing was written", there.join(" and ") + if there.len() > 1 { " are" } else { " is" }));
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        crate::die(format!("cannot create the folder {}: {e}", dir.display()));
    }
    let manifest = format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\n\n[dependencies]\n", name_of(dir));
    let (mut made, mut kept) = (vec![], vec![]);
    for (f, text) in [("fledge.toml", manifest.as_str()), ("main.fdg", MAIN), (".gitignore", IGNORE), ("AGENTS.md", crate::query::AGENTS_TEMPLATE)] {
        // create_new: never over a file that came in the meantime
        match std::fs::File::options().write(true).create_new(true).open(dir.join(f)).and_then(|mut o| o.write_all(text.as_bytes())) {
            Ok(()) => made.push(esc(&show(f))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => kept.push(esc(&show(f))),
            Err(e) => crate::die(format!("cannot write {}: {e}", show(f))),
        }
    }
    let kept = if kept.is_empty() { String::new() } else { format!(",\"kept\":[{}]", kept.join(",")) };
    let next: Vec<String> = ["test", "run"].iter().map(|c| esc(&format!("fledge {c} {}", show("main.fdg")))).collect();
    println!("{{\"ok\":true,\"created\":[{}]{kept},\"next\":[{}]}}", made.join(","), next.join(","));
    0
}
