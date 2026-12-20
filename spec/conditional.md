# Conditional compilation and build constants

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For code that exists only on some platforms, backends or builds: Metal or Vulkan, iOS haptics, a fixed-point build, a debug overlay.

```text
const TRACE = feature("trace")           // true with `fledge run --feature trace`
const MOBILE = target.os == "ios" || target.os == "android"

if target.os == "macos" {                // at the top level: only the items of the branch that holds exist
	extern fn haptics(level: int) = "mac_haptics"
	fn buzz() { haptics(2) }
} else {
	fn buzz() {}
}

fn draw() {
	if TRACE {                           // in a function: the other branch is dropped before it is checked
		trace_frame()
	}
}
```

| Name | Value |
|---|---|
| `target.os` | `"macos"`, `"linux"`, `"windows"` (more with new targets) |
| `target.arch` | `"arm64"` or `"x86_64"` |
| `feature("name")` | true when the build has `--feature name` |

- `--feature a,b` or `--feature a --feature b` on `run`, `test`, `check`, `build` and `fix`. Without it every
  feature is false. `--target-os ios` and `--target-arch` set the target, so that `fledge check --target-os ios`
  checks the iOS branches on a Mac; the build still makes code for this machine.
- A top-level `if` may use only `target.*`, `feature(...)`, literals, `==`, `!=`, `!`, `&&` and `||`, and holds
  `fn`, `struct`, `enum`, `const`, `test`, `extern fn` and `link` items. The other branches are parsed, not checked.
- In a function, an `if` whose condition is made only of literals, constants, `target.*` and `feature(...)` keeps
  only the branch that holds; the other one is not checked, so it may name functions that exist only on another
  platform. Check each configuration you ship: `fledge check --feature gpu --target-os ios main.fdg`.
- `const` takes `target.*` and `feature(...)` like other constants.
- A local, global, constant or file named `target`, or a function named `feature`, hides these names.
- Errors: FDG0021 for `target.name` that does not exist, a top-level condition that uses other names, or
  `feature` without a name in quotes.

Values computed by functions once at start belong in globals (spec/globals.md): `let table = make_table()`.
