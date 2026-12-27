# unwrap

Lays the surface of meshes flat on sheets without overlap, in [Fledge](https://github.com/chromealex/fledge) alone. This
gives the second texture coordinates that light maps, baked textures and painting on a model need.

```fdg
use unwrap

fn main() {
	// A square of two triangles, 2 units a side.
	let points = [unwrap.Vec { x: 0.0, y: 0.0, z: 0.0 }, unwrap.Vec { x: 2.0, y: 0.0, z: 0.0 }, unwrap.Vec { x: 2.0, y: 0.0, z: 2.0 }, unwrap.Vec { x: 0.0, y: 0.0, z: 2.0 }]
	let mesh = unwrap.Mesh { points: points, normals: [], corners: [0, 2, 1, 0, 3, 2] }
	let o = unwrap.plain()
	o.scale = 16.0   // pixels for one unit
	o.gap = 2        // free pixels around each chart
	match unwrap.unfold([mesh], o) {
		ok(r) => {
			print($"{r.width} x {r.height}, {r.charts} charts")
			for p in r.parts[0].points { print($"{p.from}: {p.x} {p.y} on sheet {p.sheet}") }
		}
		err(e) => print(e)
	}
}
```

`unfold` cuts each mesh into charts, parts that can be laid flat with little stretching, and packs those of all meshes
together. Each mesh gives a part with its triangles in the same order. Where the surface was cut, one point becomes
several; `from` says which point each was.

- What to set: `scale` or `size` of a sheet, `gap`, and `max_cost`, where less means more and flatter charts. All options
  with their meaning are in `options.fdg`; `plain()` gives good ones to begin with.
- With a `size` and a `scale` there may be several sheets. Without a `scale` it is chosen so that all fits about one
  sheet of `size`, which may then grow a little.
- Triangles without an area, or with a coordinate that is NaN or beyond 1,000,000, get no place: their points have
  the chart -1. Sheets have at most 32,768 pixels a side.
- The same results on every platform. They are those of [xatlas](https://github.com/jpcy/xatlas), which it follows, but
  where that has errors, and but for the last bits of charts that are not flat: there xatlas depends on the C library of
  the platform. See NOTICE for its authors.
- A release build on an Apple M3 Ultra takes 1.2 s for a ball of 10,000 triangles and 0.4 s for hills of 9,800; the C++
  original takes 1.0 and 0.6 s on one thread.
- Not there: charts from texture coordinates that a mesh already has, materials, polygons with more than three corners,
  a picture of the sheet, several threads.

Run `fledge test unwrap.fdg` to check the package. MIT license.
