# sampling

Points that cover a square or a box more evenly than independent random ones, in
[Fledge](https://github.com/chromealex/fledge). It uses whole numbers only: the same seed gives the same points on every
machine.

```fledge
use random
use sampling

fn main() {
	let p = sampling.halton(5)
	print($"{sampling.unit(p.x)} {sampling.unit(p.y)}")
	let g = random.pcg(1, 1)
	let field = sampling.Place { x: 1000, y: 1000, z: 0 }
	if let trees = sampling.disk(g, field, 50, 1000, 100000, 30) { print(len(trees.places)>200) }
}
```

- `halton`, `hammersley`, `sobol`, `radical_inverse`: sequences whose first points already cover the square evenly
- `stratified`: one random point in each cell of a grid; `latin`: up to 16 coordinates, one point in each part of each axis
- `disk`: random places in a flat or deep box that keep a distance from each other (Poisson disk sampling, Bridson);
  `darts`: the simple way, by trying places at random

Coordinates in the unit square are whole numbers in parts of 2^32; `unit` gives a float.
