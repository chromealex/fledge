# fs: folders, paths, copies, file details

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use fs`. Whole files: built-ins `read_file`, `write_file` (a failure stops the program), `file_exists`.

| Call | Result |
|---|---|
| `fs.list(dir)` | `[str]!`: the names in a folder, sorted, without `.` and `..` |
| `fs.walk(dir)` | `[str]!`: the paths of all files below a folder, at any depth, sorted; no folders; unreadable folders below are skipped |
| `fs.info(path)` | `fs.Info!`: size, time of the last change, kind and permissions |
| `fs.walk_info(dir)` | `[fs.Found]!`: the files of `walk`, each with `path` and `info`, read with the folder: faster than `info` on each path; a file whose details cannot be read (gone, a broken link) is left out |
| `fs.files(dir)` | `fs.Files!`: the files of `walk_info` one by one, for `for f in fs.files(dir)? { }`, in little memory; `fs.files_next(w)`, `fs.files_stop(w)`, `fs.files_err(w)`; a `for` fails at an error itself |
| `fs.exists(path)`, `fs.is_dir(path)` | bool |
| `fs.is_link(path)` | bool: `path` itself is a link; everything else is about what it leads to |
| `fs.real(path)` | `str!`: the whole path of what is there, from the root, without links, `.` and `..`; an error on WASI |
| `fs.link(from, to)` | `!`: gives a file a second name (a hard link); an error when `to` is taken, so of two programs only one gets it; an error on Android |
| `fs.free_space(path)` | `long!`: bytes that this program can still write to the disk with this file or folder; an error on WASI |
| `fs.sync(path)` | `!`: waits until the file is on the disk, for data that has to survive a power cut; after a new name or `rename` also `fs.sync` of the folder |
| `fs.make_dir(path)` | `!`: makes the folder and those above it; one that exists is fine |
| `fs.remove(path)` | `!`: removes a file, or a folder with everything in it |
| `fs.copy(from, to)` | `!`: copies a file, or a folder with everything in it (on macOS a new folder of plain files is an APFS clone, as `cp -c`); onto or into itself is an error |
| `fs.rename(from, to)` | `!`: moves or renames, and replaces a file that is there; a link onto the file that it leads to is an error; two hard links of one file both stay |
| `fs.read(path, at, n)` | `str!`: up to n bytes from byte `at` on (from 0); fewer at the end, "" past it |
| `fs.write(path, s)`, `fs.append(path, s)` | `!`: replace or add to a file (made if missing); a failure is an error value |
| `fs.temp_file()`, `fs.temp_dir()` | `str!`: path of a new empty file or folder in the temporary folder |
| `fs.lines(path)`, `fs.next(l)`, `fs.stop(l)` | `fs.Lines!`; then each line without `\n` or `\r\n`, `str?`, none at the end or after an error; a file of any size: `for line in l { }` |
| `fs.err(l)` | why the lines ended too early, or "": for `fs.next`; a `for` over the lines fails at an error itself (spec/streams.md) |
| `fs.join(a, b)` | `a/b`, with one `/`; `b` alone if it starts with `/` |
| `fs.dir(p)`, `fs.base(p)`, `fs.ext(p)` | `a/b.txt` gives `a`, `b.txt`, `.txt`; a path without folder has dir `.` |

```
struct Info {
	size: long
	modified: f64    // seconds since 1970-01-01 UTC
	is_dir: bool
	is_file: bool
	mode: int          // permission bits: 0o644 is 420
}
```

Errors name the action, the path and the reason from the system: `fs: cannot list logs: No such file or directory`.
Links to folders (on Windows also junctions) are not followed by `walk` and `remove`; `copy` copies what they lead to. Paths are text as the system takes it: `/` between folders.

```
use fs

fn main() {
	let out = "build/pages"
	fs.make_dir(out)?
	var total: long = 0
	for p in fs.walk("pages")? {
		if fs.ext(p)==".md" {
			total += fs.info(p)?.size
			fs.copy(p, fs.join(out, fs.base(p)))?
		}
	}
	print("copied "+str(total)+" bytes")
	let tmp = fs.temp_dir()?
	fs.remove(tmp)?
}
```
