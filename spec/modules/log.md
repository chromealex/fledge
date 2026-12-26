# log: messages with level and time

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`use log`. Each message is one line on stderr, or at the end of a file, with the time in UTC.

| Call | Result |
|---|---|
| `log.debug(text)`, `log.info(text)`, `log.warn(text)`, `log.error(text)` | writes a message of that level |
| `log.with(level, text, fields)` | the same with fields, a `{str: str}`: `log.with(log.Warn, "slow", {"ms": "120"})` |
| `log.set_level(level)` | leaves out messages below `level`; at the start it is `log.Info` |
| `log.to_file(path)` | `!`: from now on adds the messages to the end of this file |
| `log.to_stderr()` | back to stderr |
| `log.json_lines(on)` | one JSON object per line instead of text |

```
enum Level { Debug, Info, Warn, Error }
```

Text lines: the time, the level in five letters, the text, then `key=value` per field in the order given;
a value with spaces, quotes, `=` or a line break is quoted as in JSON. In the text and the keys a line break
is `\n` and other control characters but the tab are written as in JSON too, so a message never makes a second line.

```text
2026-12-18T09:30:00.123Z INFO  started
2026-12-18T09:30:01.040Z WARN  slow request path="/a b" ms=120
```

JSON lines: `{"time":"2026-12-18T09:30:01.040Z","level":"warn","msg":"slow request","path":"/a b","ms":"120"}`.

Every line is written at once, without a buffer, so lines of several programs that log to one file do not mix,
and nothing is lost when the program stops. Where messages go and the level hold for the whole program.

Any task may log, and may change where the log goes: each line is written whole to one file.

```
use log

fn main() {
	log.set_level(log.Debug)
	log.to_file("app.log")?
	log.json_lines(true)
	log.info("started")
	for f in ["a.txt", "b.txt"] {
		if !file_exists(f) {
			log.with(log.Warn, "missing file", {"name": f})
			continue
		}
		log.debug("reading "+f)
	}
	log.error("done with errors")
}
```
