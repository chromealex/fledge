# time

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Clocks, dates and formats: `use time`. A time is a `long`: milliseconds since 1970-01-01 00:00 UTC.
A duration is a `long` of milliseconds too: `time.SECOND`, `time.MINUTE`, `time.HOUR`, `time.DAY`.

| Call | Result |
|---|---|
| `time.now()` | the time now |
| `time.monotonic()` | nanoseconds since some fixed moment; never goes back |
| `time.sleep(ms)` | waits |
| `time.utc(t)`, `time.local(t)` | `time.Date` of t in UTC or in the local time zone |
| `time.make(year, month, day, hour, minute, second)` | time of a UTC date |
| `time.format(t, format)` | text of t in UTC |
| `time.format_local(t, format)` | text of t in the local time zone |
| `time.parse(s, format)` | the time, `long!`; UTC unless the format has `%z` |
| `time.duration(ms)` | text such as `1h2m3.5s`, `250ms` |

`time.Date` has the fields `year`, `month` (1-12), `day` (1-31), `hour`, `minute`, `second`, `ms`,
`weekday` (0 Monday to 6 Sunday), `yearday` (1-366) and `offset` (minutes east of UTC; 0 for `time.utc`).

Formats, as in C's strftime:

`%Y` year, `%m` month 01-12, `%d` day, `%H` hour 00-23, `%M` minute, `%S` second, `%j` day of the year,
`%a` `Mon`, `%b` `Jan`, `%%` `%`; `%f` microseconds, 6 digits (parse takes 1 to 9);
`%z` `+0200` (parse also takes `Z` and `+02:00`).

`time.monotonic()` is for differences within one run. While the system sleeps it stands still on macOS, iOS, Linux
and Android and goes on on Windows; `time.now()` always goes on, but jumps when the clock is set.

Parse must match the whole text; its error says where it does not. Years are 1 to 9999. No leap seconds.

```
use time

fn main() {
	let start = time.monotonic()
	let t = time.now()
	print(time.format(t, "%Y-%m-%dT%H:%M:%SZ"))
	print(time.local(t).hour)
	let week = time.make(2026, 1, 1, 0, 0, 0)+7*time.DAY
	print(time.format(week, "%a %d %b"))              // Thu 08 Jan
	print(time.duration((time.monotonic()-start)/1_000_000))
}
```
