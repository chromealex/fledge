# terminal: colours, cursor, size and keys

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For programs that draw on a terminal: coloured text, moving the cursor, reading single key presses.

Colours are ANSI codes. They are left out when stdout is no terminal, or NO_COLOR is set; FORCE_COLOR keeps them.

| Call | Result |
|---|---|
| `color(s, name)`, `background(s, name)` | s in a colour: black, red, green, yellow, blue, magenta, cyan, white, gray, "bright red" ... "bright white" |
| `rgb(s, r, g, b)` | s in any colour |
| `bold(s)`, `dim(s)`, `underline(s)` | |
| `strip(s)` | s without escape codes |
| `set_color(on)` | colours on or off, whatever the environment says |
| `is_terminal()` | whether stdout is a terminal |
| `width()`, `height()` | size in cells; 80 x 24 when unknown |
| `write(s)` | writes s at once, without a line break |
| `clear()`, `clear_line()` | the screen; the line of the cursor |
| `move(x, y)` | cursor to column x, row y, from 0 |
| `cursor(visible)` | shows or hides the cursor |
| `raw(on)` | raw mode: keys come at once, without echo, Ctrl+C is a key; undone at exit; false without a terminal |
| `key(ms)` | the next key, waiting at most ms (-1: always); "" if none came, "eof" at the end of input |
| `progress(done, total, width)` | a bar such as `[=====     ]  50%` |

Keys are the character typed ("a", "A", "é", "?") or a name: "enter", "tab", "backspace", "escape", "space",
"up", "down", "left", "right", "home", "end", "pageup", "pagedown", "insert", "delete", "f1" to "f12",
"shift+tab", "ctrl+a" to "ctrl+z". Without raw mode keys come after Enter.

```
use terminal

fn main() {
	terminal.raw(true)
	terminal.clear()
	print(terminal.bold(terminal.color("Press keys, q quits", "green"))+"\r")
	while true {
		let k = terminal.key(-1)
		if k=="q"||k=="ctrl+c"||k=="eof" {
			break
		}
		terminal.clear_line()
		terminal.write("key: "+k)
	}
	terminal.raw(false)
	print("")
}
```
