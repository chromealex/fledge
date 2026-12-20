# audio: sounds to make, mix, play and record

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Sound in memory, from files, and through the sound device (miniaudio, vendored; nothing to install).

```
struct Sound { rate: int, channels: int, samples: [f32] }   // -1 to 1; stereo alternates left, right
const RATE = 44100                                          // sounds made here are mono at this rate
```

| Call | Result |
|---|---|
| `tone(freq, seconds, shape)` | shape "sine", "square", "saw" or "triangle", amplitude 1 |
| `noise(seconds, seed)` | white noise, the same for a seed |
| `silence(seconds)` | |
| `mix(s, src, at, gain)` | adds src times gain into s from `at` seconds; what passes the end of s is left out |
| `gain(s, g)` | multiplies s by g |
| `concat(a, b)` | new sound, a then b |
| `frames(s)`, `seconds(s)` | length |
| `play(s)` | `!`; returns at once; sounds playing together are mixed, other rates resampled |
| `playing()`, `wait()`, `stop()` | how many play; wait until none; end all |
| `record(seconds)` | `Sound!` from the default input, mono |
| `read(path)` | `Sound!` from WAV, FLAC or MP3. A pipe works too (`/dev/stdin`, up to 2 GB): it is read into memory first |
| `write(path, s)` | `!`: 16-bit WAV |

`mix` and `gain` change s; the rest make new sounds. Mix sounds of the same rate. Mono mixed into stereo goes to both
sides at full volume; stereo mixed into mono gives the average, `(left + right) / 2`, rounded once together with the gain.
With more channels: mono gets the average of all; otherwise channel goes to channel, channels that s does not have are left
out, and those that src does not have get its last one.
FLEDGE_AUDIO=null plays and records nothing, for tests.

```
use audio

fn main() {
	let song = audio.silence(2.0)
	let notes = [262.0, 330.0, 392.0, 523.0]
	for i in 0..len(notes) {
		audio.mix(song, audio.tone(notes[i], 0.4, "triangle"), f64(i)*0.5, 0.3)
	}
	audio.write("song.wav", song)?
	audio.play(song)?
	audio.wait()
}
```
