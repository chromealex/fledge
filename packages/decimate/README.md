# decimate

Fewer triangles for [Fledge](https://github.com/chromealex/fledge): makes the coarser levels of detail of a mesh. It
moves edges together where that changes the shape least, and makes no new points, so all levels can use the same ones.
Seams of colour and texture stay closed. No capabilities.

```fdg
use decimate

fn main() {
	// a flat sheet of 8 x 8 squares
	let points = map(range(0, 81), i => decimate.Point { x: f32(i%9), y: f32(i/9), z: 0.0 })
	let triangles: [int] = []
	for y in 0..8 {
		for x in 0..8 {
			let a = y*9+x
			for i in [a, a+1, a+9, a+1, a+10, a+9] { push(triangles, i) }
		}
	}
	let r = decimate.reduce(points, triangles, 10, 0.01, decimate.plain())
	print(len(r.triangles)/3)   // 10
	print(r.error*decimate.size(points))   // how far off, in the units of the points
}
```

`reduce` takes how many triangles are wanted and the largest error as a part of the size of the mesh; what comes first
ends it. The options keep the open border or single points, take errors as distances (`absolute`), and take more values of each point (normals, colours) with a
weight, so that they count as well as the shape.

- The same results to the bit as `meshopt_simplifyWithAttributes` of meshoptimizer 1.3, which it follows; see NOTICE.
- 500,000 triangles to a quarter: 0.15 s in a release build on an Apple M3 Ultra, 0.27 s with 8 more values; the C++
  original takes 0.09 and 0.15.
- Not there: its options sparse, prune, regularize and permissive, new positions, and the quick simplifier for points.

Run `fledge test decimate.fdg` to check the package. MIT license.
