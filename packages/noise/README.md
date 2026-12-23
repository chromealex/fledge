# noise

Deterministic noise in 2D and 3D for [Fledge](https://github.com/chromealex/fledge): value, gradient, simplex and
cellular noise, fractal sums, domain warping and curl. Every result comes with its slope. Integers only, so the
results are the same on every machine. The package requests no capabilities.

```fdg
use noise

fn main() {
	let p = noise.Vec { x: 3*noise.ONE/2, y: noise.ONE/4, z: 0 }   // the point (1.5, 0.25)
	if let s = noise.fractal(p, 7, noise.plane(0, 0), noise.fbm(4)) {
		print(f64(s.value)/65536.0)                                   // about -1 to 1
	}
}
```

Positions, values and slopes are Q16: `noise.ONE`, 65536, is one lattice cell. `noise.plane(x, y)` and
`noise.space(x, y, z)` say how many cells the noise repeats after on each axis; 0 for never.
In a plane z is ignored. All functions take a position, a `u64` seed and such a domain, and give `none` for a position
beyond 2^30 cells, a period above 100,000,000 or options out of range.

| Call | Result |
|---|---|
| `value(p, seed, d)` | smoothly joined random values |
| `gradient(p, seed, d)` | noise in the manner of Perlin, 0 at whole positions |
| `simplex(p, seed, d)` | simplex noise, only for a domain without periods |
| `simplex_skewed(p, seed, d)` | simplex noise that repeats along the skewed axes of its lattice |
| `cellular(p, seed, d)` | `Cells`: squared distances to the `first` and `second` nearest feature point, in Q32 |
| `fractal(p, seed, d, f)` | the weighted mean of several octaves |
| `vector(p, seed, d, f)` | `Samples`: independent fractal noise for `x`, `y` and `z` |
| `warp(p, seed, d, w)` | fractal noise at a position that other noise has moved |
| `curl(p, seed, d, f)` | a `Vec` flow without sources or sinks |

A `Sample` has `value` and `slope`, a `Vec`. `noise.fbm(octaves)` makes the usual `Fractal`; its fields are
`octaves` (1 to 16), `lacunarity` (1 to 8), `gain` (0 to `ONE`), `basis` (`Value`, `Gradient`, `Simplex`) and `mode`
(`Fbm`, `Turbulence`, `Ridged`, `Billow`). A `Warp` has a `carrier` and a `displacement`, both `Fractal`, and a
`strength` in Q16 from -8 to 8.

Run `fledge test noise.fdg` to check the package. MIT license.
