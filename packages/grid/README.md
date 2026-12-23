# grid

Algorithms on 2D and 3D grids in [Fledge](https://github.com/chromealex/fledge): distances, connected parts,
flood fill, growing and shrinking, exact distance transform, propagation and watershed.
Integers only, so the results are the same on every machine. The package requests no capabilities.

```fdg
use grid

fn main() {
	let open = [true, true, false, false, true, true]   // 3 x 2, row by row
	if let steps = grid.distance(3, 2, open, [0]) {
		print(steps[5])                                  // 3
	}
}
```

A cell is a row-major index from zero, `y*width+x`. Every function gives `none` for a wrong size, cell or option.

| `use grid` | Result |
|---|---|
| `distance(w, h, passable, seeds)` | steps to the nearest seed, 4 neighbours; -1 where there is no way |
| `components(w, h, mask, mode)` | the smallest cell of each cell's part; -1 outside the mask |
| `flood_fill(w, h, mask, seed, mode)` | the cells connected to `seed`, nearest first |
| `morphology(w, h, mask, op, n, mode)` | the mask grown (`Dilate`) or shrunk (`Erode`) `n` times, at most 256 |
| `boundary(w, h, mask, mode)` | the cells of the mask at an empty cell or at the edge |
| `squared_distance(w, h, seeds)` | exact squared straight-line distance; `INFINITE` without seeds |
| `signed_squared_distance(w, h, mask)` | to the nearest cell of the other kind, negative inside the mask |
| `propagate(w, h, passable, source, loss, n, mode)` | the largest value that arrives, less `loss` for each step |
| `watershed(w, h, elevation, passable, seeds, mode)` | the label of the seed with the lowest pass to each cell |

`mode` is `grid.Four` or `grid.Eight`. A grid has at most 4096 cells on a side and 262,144 in all.

`use grid/volume` has `distance`, `flood_fill` (cells in ascending order) and `components` for a
`volume.Box { width, height, depth }` of up to 1,048,576 cells, with `volume.Six`, `Eighteen` or `TwentySix`
neighbours. A cell is `(z*height+y)*width+x`.
`nearest_seed(b, seeds)` gives the nearest of some cells in a straight line for each cell, exactly; with depth 1 it works
on a flat grid.

Run `fledge test grid.fdg` and `fledge test volume.fdg` to check the package. MIT license.
