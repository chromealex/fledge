# spatial

Indexes in [Fledge](https://github.com/chromealex/fledge) that find boxes and points in space: what meets a box, what
is near, which pairs touch. Answers are exact and the same on every machine. The package requests no capabilities.

```fdg
use spatial
use spatial/bvh
use spatial/cells

fn main() {
	let items = map(range(0, 100), i => spatial.Item { id: i, box: spatial.box(i*10, 0, 0, i*10+4, 4, 4) })
	if let t = bvh.tree(items) {
		print(len(bvh.query(t, spatial.box(0, 0, 0, 25, 1, 1))))                     // 3
		print(bvh.nearest(t, spatial.Point { x: 508, y: 0, z: 0 }, 1)[0])           // 51
	}
	if let c = cells.cells(10) {
		for e in items { cells.put(c, e.id, e.box) }
		cells.erase(c, 51)
		print(cells.nearest(c, spatial.Point { x: 508, y: 0, z: 0 }, 1)[0])         // 50
	}
}
```

Boxes have whole coordinates, at most `spatial.LIMIT` (2^62) either way, and both corners belong to them. For a flat
world leave z at 0. Ids are any `long`. Answers are ids in ascending order; `nearest` sorts by distance, then id.

| Module | For | Functions |
|---|---|---|
| `spatial/cells` | many boxes of similar size that come and go | `cells(size)`, `put`, `erase`, `query`, `within`, `nearest`, `segment` |
| `spatial/moving` | boxes of any size that move all the time | `tree(margin)`, `put`, `erase`, `query` |
| `spatial/rtree` | boxes that come and go, up to 2^31 | `tree()`, `tree_of(items)`, `put`, `erase`, `query` |
| `spatial/bvh` | all boxes known at once | `tree(items)`, `query`, `nearest`, `pairs`, `pairs_between`, `visible`, `refit`, `rebuild` |
| `spatial/sweep` | all pairs that meet, again and again | `sweep()`, `update`, `pairs` |
| `spatial/kd` | points with f64 coordinates that stay | `tree(points)`, `within`, `nearest` |
| `spatial/voxels` | cubes in a large, mostly empty world, and rays through it | `tree(levels, voxels)`, `get`, `ray` |
| `spatial/curve` | cells in an order that keeps neighbours together | `morton`, `hilbert`, `morton_cell`, `hilbert_cell` |

`fledge outline` on a module lists everything with its types. A function that makes something gives `none` for values
that are not valid; `put`, `update` and `refit` say `false` and change nothing; a question gives an empty list.

MIT license.
