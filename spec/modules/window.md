# window: a window, keys, mouse and 2D drawing

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

A window shows its RGBA pixels (as in `image`). It needs SDL2 (`brew install sdl2`, `apt install libsdl2-2.0-0`;
or FLEDGE_SDL2=path), loaded when one opens.

```
struct Window { width: int, height: int, pixels: [u8] }
```

| Call | Result |
|---|---|
| `open(title, width, height)`, `close(w)` | `Window!`; the picture scales with the window. Use a window only on the thread that opened it; another one stops the program (FDG1008) |
| `offscreen(width, height)` | `Window!` without screen or SDL2, for tests |
| `open_gpu(title, width, height, hidden)` | `Window!` drawn by Vulkan (EXPERIMENTAL): pixels not shown |
| `native(w)`, `pixel_width(w)`, `pixel_height(w)`, `resized(w)` | `Native { kind, display, handle }` for `vk.create_surface`; drawable size; resized in the last frame |
| `frame(w)` | shows the pixels, reads input, waits for the next frame; false once closed |
| `rgb(r, g, b)` | a colour `0xRRGGBB` as int; colours here are opaque |
| `clear(w, c)`, `pixel(w, x, y, c)`, `line(w, x0, y0, x1, y1, c)` | |
| `rect(w, x, y, width, height, c)`, `circle(w, x, y, radius, c)` | filled |
| `text(w, x, y, s, size, c)` | ASCII, 6 x 8 pixels a letter times size; returns the width |
| `image(w, img, x, y)`, `picture(w)` | draws an `image.Image` with alpha; copy of the pixels as one |
| `down(w, key)`, `pressed(w, key)` | held; went down since the last frame |
| `mouse_x(w)`, `mouse_y(w)`, `wheel(w)`, `mouse_down(w, b)`, `clicked(w, b)` | b: 1 left, 2 middle, 3 right |
| `time()` | seconds, for animation |
| `send_key(w, key, down)`, `send_mouse(w, x, y, button, down)` | input for tests offscreen |

Keys: "a" to "z", "0" to "9", "space", "enter", "escape", "tab", "backspace", "left", "right", "up", "down",
"shift", "ctrl", "alt", "f1" to "f12".

```
use window

fn main() {
	let w = window.open("game", 320, 240)?
	while window.frame(w)&&!window.pressed(w, "escape") {
		window.clear(w, window.rgb(0, 0, 40))
		window.rect(w, window.mouse_x(w), 100, 20, 20, 0xFFCC00)
		window.text(w, 4, 4, "hello", 2, 0xFFFFFF)
	}
}
```
