//! `fledge completion bash|zsh|fish|powershell`: a script that completes commands, their options and files. It is
//! made from the text of `fledge --help`, so a command or option that is in the help is completed.
use std::collections::BTreeMap;

pub struct Command {
    pub name: String,
    pub about: String,
    pub flags: Vec<String>,
}

fn is_word(w: &str) -> bool {
    w.len() > 1 && w.starts_with(|c: char| c.is_ascii_lowercase()) && w.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
/// `--release`, `-o` and `--contracts=all` in a line of the help.
fn flags(line: &str) -> Vec<String> {
    let mut v = vec![];
    for w in line.split([' ', '[', ']', ',', ';', '(', ')', ':', '`', '|']) {
        let long = w.strip_prefix("--").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_lowercase()) && r.bytes().all(|c| c.is_ascii_lowercase() || c == b'-' || c == b'='));
        let short = w.len() == 2 && w.starts_with('-') && w.as_bytes()[1].is_ascii_lowercase();
        if (long || short) && !v.iter().any(|x| x == w) {
            v.push(w.to_string());
        }
    }
    v
}

/// The commands of the help texts in their order: lines `  fledge NAME ... about`, with what follows them.
pub fn commands(help: &str) -> Vec<Command> {
    let mut all: Vec<Command> = vec![];
    let mut now: Vec<usize> = vec![];
    let mut general: Vec<(Vec<String>, Vec<String>)> = vec![];
    for line in help.lines() {
        let t = line.trim_start();
        let indent = line.len() - t.len();
        let usage = t.split("  ").next().unwrap_or("");
        let about = t[usage.len()..].trim();
        if let (Some(r), 2) = (t.strip_prefix("fledge "), indent) {
            now.clear();
            for n in r.split([' ']).next().unwrap_or("").split('|').filter(|n| is_word(n)) {
                let i = all.iter().position(|c| c.name == n).unwrap_or_else(|| {
                    all.push(Command { name: n.into(), about: about.into(), flags: vec![] });
                    all.len() - 1
                });
                now.push(i);
            }
        } else if indent == 2 && t.starts_with('-') {
            now.clear(); // an option of the commands in ( )
        } else if indent < 2 {
            now.clear();
        }
        let found = flags(t);
        // (run, test, build) and (also test, build)
        let named: Vec<String> = t.split('(').skip(1).filter_map(|p| p.split_once(')')).flat_map(|p| {
            let l: Vec<String> = p.0.trim_start_matches("also ").split(", ").map(String::from).collect();
            if l.iter().all(|w| is_word(w)) { l } else { vec![] }
        }).collect();
        if !named.is_empty() {
            // only what stands before the list: an option in the text behind it is another one's
            general.push((named, flags(usage)));
        }
        for &i in &now {
            for f in &found {
                if !all[i].flags.contains(f) {
                    all[i].flags.push(f.clone());
                }
            }
        }
    }
    for (names, flags) in general {
        for c in all.iter_mut().filter(|c| names.contains(&c.name)) {
            for f in &flags {
                if !c.flags.contains(f) {
                    c.flags.push(f.clone());
                }
            }
        }
    }
    all
}

/// Words that follow a command, other than options and files.
fn words(from: &[&str]) -> BTreeMap<&'static str, Vec<String>> {
    let mut spec: Vec<String> = crate::stdlib::TOPICS.iter().map(|t| t.0.to_string()).collect();
    spec.extend(crate::stdlib::MODULES.iter().map(|m| m.name.to_string()));
    spec.extend(from.iter().map(|f| format!("from-{f}")));
    BTreeMap::from([
        ("spec", spec),
        ("explain", crate::explain::codes().iter().map(|c| c.to_string()).collect()),
        ("completion", SHELLS.iter().map(|s| s.to_string()).collect()),
    ])
}
const SHELLS: [&str; 4] = ["bash", "zsh", "fish", "powershell"];

/// `helps`: the help texts; `from`: the languages of `fledge spec from-LANG`.
pub fn cli(args: &[String], helps: &[&str], from: &[&str]) -> i32 {
    let [shell] = args else { crate::die("usage: fledge completion bash|zsh|fish|powershell".into()) };
    let mut all: Vec<Command> = vec![];
    for c in helps.iter().flat_map(|h| commands(h)) {
        match all.iter_mut().find(|a| a.name == c.name) {
            Some(a) => {
                for f in c.flags {
                    if !a.flags.contains(&f) {
                        a.flags.push(f);
                    }
                }
            }
            None => all.push(c),
        }
    }
    let words = words(from);
    print!("{}", match shell.as_str() {
        "bash" => bash(&all, &words),
        "zsh" => zsh(&all, &words),
        "fish" => fish(&all, &words),
        "powershell" | "pwsh" => powershell(&all, &words),
        s => crate::die(format!("there is no completion for `{s}`; there are {}", SHELLS.join(", "))),
    });
    0
}

type Words = BTreeMap<&'static str, Vec<String>>;

fn names(all: &[Command]) -> String {
    all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" ")
}

fn bash(all: &[Command], words: &Words) -> String {
    let mut s = format!(
        "# fledge completion for bash: source <(fledge completion bash)\n_fledge() {{\n\tlocal cur=${{COMP_WORDS[COMP_CWORD]}} flags= words= f\n\tCOMPREPLY=()\n\tif [ \"$COMP_CWORD\" -eq 1 ]; then\n\t\twords=\"{} --help --version\"\n\telse\n\t\tcase ${{COMP_WORDS[1]}} in\n",
        names(all)
    );
    for c in all {
        let w = words.get(c.name.as_str()).map_or(String::new(), |w| format!(" words=\"{}\"", w.join(" ")));
        s += &format!("\t\t\t{}) flags=\"{}\"{w} ;;\n", c.name, c.flags.join(" "));
    }
    s += "\t\tesac\n\tfi\n\tcase $cur in\n\t\t-*) COMPREPLY=($(compgen -W \"$flags\" -- \"$cur\")); [ \"$COMP_CWORD\" -gt 1 ] && return ;;\n\tesac\n\tCOMPREPLY+=($(compgen -W \"$words\" -- \"$cur\"))\n\tif [ -z \"$words\" ] || [ \"$COMP_CWORD\" -eq 1 ]; then\n\t\twhile IFS= read -r f; do\n\t\t\tif [ -d \"$f\" ]; then COMPREPLY+=(\"$f/\"); else case $f in *.fdg) COMPREPLY+=(\"$f\") ;; esac; fi\n\t\tdone < <(compgen -f -- \"$cur\")\n\tfi\n}\ncomplete -o nospace -o filenames -F _fledge fledge\n";
    // a space after a word, none after a folder
    s.replace(" -o nospace", "")
}

fn zsh(all: &[Command], words: &Words) -> String {
    let q = |t: &str| t.replace('\'', "'\\''");
    let mut s = String::from("#compdef fledge\n# fledge completion for zsh: source <(fledge completion zsh), or save as _fledge in a folder of $fpath\n_fledge() {\n\tlocal -a cmds\n\tcmds=(\n");
    for c in all {
        s += &format!("\t\t'{}:{}'\n", c.name, q(&c.about.replace(':', "\\:")));
    }
    s += "\t)\n\tif (( CURRENT == 2 )); then\n\t\t_describe command cmds\n\t\tcompadd -- --help --version\n\t\t_files -g '*.fdg'\n\t\treturn\n\tfi\n\tcase $words[2] in\n";
    for c in all {
        let mut parts = vec![];
        if !c.flags.is_empty() {
            parts.push(format!("[[ $PREFIX == -* ]] && compadd -- {}", c.flags.join(" ")));
        }
        parts.push(match words.get(c.name.as_str()) {
            Some(w) => format!("compadd -- {}", w.join(" ")),
            None => "_files -g '*.fdg'".into(),
        });
        s += &format!("\t\t{}) {} ;;\n", c.name, parts.join("; "));
    }
    s + "\tesac\n}\nif [[ $zsh_eval_context[-1] == loadautofunc ]]; then _fledge \"$@\"; else compdef _fledge fledge; fi\n"
}

fn fish(all: &[Command], words: &Words) -> String {
    let q = |t: &str| t.replace('\\', "\\\\").replace('\'', "\\'");
    let mut s = String::from("# fledge completion for fish: fledge completion fish | source\ncomplete -c fledge -e\ncomplete -c fledge -f\ncomplete -c fledge -n __fish_use_subcommand -k -a '(__fish_complete_suffix .fdg)'\ncomplete -c fledge -n __fish_use_subcommand -l help\ncomplete -c fledge -n __fish_use_subcommand -l version\n");
    for c in all {
        s += &format!("complete -c fledge -n __fish_use_subcommand -a {} -d '{}'\n", c.name, q(&c.about));
        let on = format!("-n '__fish_seen_subcommand_from {}'", c.name);
        for f in &c.flags {
            let f = match f.strip_prefix("--") {
                Some(f) if f.contains('=') => format!("-a '--{f}'"),
                Some(f) => format!("-l {f}"),
                None => format!("-s {}", &f[1..]),
            };
            s += &format!("complete -c fledge {on} {f}\n");
        }
        s += &match words.get(c.name.as_str()) {
            Some(w) => format!("complete -c fledge {on} -a '{}'\n", w.join(" ")),
            None => format!("complete -c fledge {on} -k -a '(__fish_complete_suffix .fdg)'\n"),
        };
    }
    s
}

fn powershell(all: &[Command], words: &Words) -> String {
    let list = |v: &[String]| v.iter().map(|w| format!("'{w}'")).collect::<Vec<_>>().join(",");
    let mut s = String::from("# fledge completion for PowerShell: fledge completion powershell | Out-String | Invoke-Expression\nRegister-ArgumentCompleter -Native -CommandName fledge -ScriptBlock {\n\tparam($word, $ast, $cursor)\n\t$flags = [ordered]@{\n");
    for c in all {
        s += &format!("\t\t'{}' = @({})\n", c.name, list(&c.flags));
    }
    s += "\t}\n\t$words = @{\n";
    for (n, w) in words {
        s += &format!("\t\t'{n}' = @({})\n", list(w));
    }
    s + "\t}\n\t$before = @($ast.CommandElements | Where-Object { $_.Extent.EndOffset -lt $cursor -or ($word -eq '' -and $_.Extent.EndOffset -le $cursor) } | ForEach-Object { $_.ToString() })\n\t$files = $true\n\tif ($before.Count -le 1) {\n\t\t$all = @($flags.Keys) + '--help' + '--version'\n\t} else {\n\t\t$all = @($flags[$before[1]]) + @($words[$before[1]])\n\t\t$files = -not $words.ContainsKey($before[1])\n\t}\n\t$all | Where-Object { $_ -and $_.StartsWith($word) } | ForEach-Object { [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }\n\tif ($files -and -not $word.StartsWith('-')) {\n\t\tGet-ChildItem -Path \"$word*\" -ErrorAction SilentlyContinue | Where-Object { $_.PSIsContainer -or $_.Extension -eq '.fdg' } | ForEach-Object {\n\t\t\t$p = Resolve-Path -Relative $_.FullName\n\t\t\tif (-not $word.StartsWith('.')) { $p = $p -replace '^\\.[\\\\/]', '' }\n\t\t\tif ($p -match '\\s') { $p = \"'$p'\" }\n\t\t\t[System.Management.Automation.CompletionResult]::new($p, $_.Name, 'ProviderItem', $p)\n\t\t}\n\t}\n}\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_lines() {
        let c = commands("X\n\n  fledge fmt [--check] FILE...    tabs;\n                     --check only lists\n  fledge run FILE [ARGS]   run\n  fledge run --interpret FILE   slow (also test)\n  fledge test FILE  t\n  --trace   (run, test) trace\n  fledge a1|b1 x  two\n  fledge FILE  same\n  fledge --version  v\n");
        let show = |n: &str| c.iter().find(|c| c.name == n).map(|c| c.flags.join(" "));
        assert_eq!(c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["fmt", "run", "test", "a1", "b1"]);
        assert_eq!(show("fmt").unwrap(), "--check");
        assert_eq!(show("run").unwrap(), "--interpret --trace");
        assert_eq!(show("test").unwrap(), "--interpret --trace");
    }
}
