# process: running programs, environment

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use process`. The arguments of your own program are the built-in `args()`; ending it is `exit(code)`.

| Call | Result |
|---|---|
| `process.run(command, args)` | `Output!`: runs a program and waits; stdin is empty |
| `process.pipe(command, args, input)` | `Output!`: the same with `input` as stdin |
| `process.shell(line)` | `Output!`: runs `line` with `/bin/sh -c`, for pipes and redirection |
| `process.env(name)` | `str?`: an environment variable, or none if it is not set |
| `process.set_env(name, value)` | `!`: sets it for this program and those it runs |
| `process.unset_env(name)` | removes it |
| `process.cwd()` | the current folder |
| `process.cd(dir)` | `!`: changes the current folder |
| `process.pid()` | the number of this process |

```
struct Output {
	code: int    // exit code; 128 + the signal number if a signal ended it
	out: str     // what it wrote to stdout
	err: str     // what it wrote to stderr
}
```

- A `command` without `/` is looked for in `PATH`. The arguments go to it as they are, without a shell: no quoting needed.
- `run` fails only when the program cannot start: `process: cannot run gti: No such file or directory`.
  A program that fails by itself gives its `code` and `err`; check them.
- It starts with the signals of a program that a shell starts: none is blocked, SIGPIPE has its default effect.
- Output is text: it ends at the first zero byte, if any.

```
use process

fn main() {
	let o = process.run("git", ["log", "--oneline", "-3"])?
	if o.code!=0 {
		print("git failed: "+o.err)
		exit(1)
	}
	for line in split(trim(o.out), "\n") {
		print(line)
	}
	let home = process.env("HOME")??"/tmp"
	let n = process.shell("ls "+home+" | wc -l")?
	print(trim(n.out)+" entries in "+home)
}
```
