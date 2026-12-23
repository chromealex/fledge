# geometry

Geometry in [Fledge](https://github.com/chromealex/fledge): hulls, triangulation, clipping, Voronoi cells, rays,
shapes that meet or move, how far apart or how deep in each other convex bodies are, and meshes cut or broken to pieces.
The results are the same on every machine, also those with f64. The package requests no capabilities.

```fdg
use geometry
use geometry/space

fn main() {
	let corners = [geometry.Point { x: 0, y: 0 }, geometry.Point { x: 4, y: 0 }, geometry.Point { x: 0, y: 3 }]
	print(len(geometry.triangulate(corners)??[]))            // 3
	let ray = space.Ray { origin: space.vec(-3.0, 0.5, 0.5), direction: space.vec(2.0, 0.0, 0.0) }
	let box = space.Box { low: space.vec(0.0, 0.0, 0.0), high: space.vec(1.0, 1.0, 1.0) }
	if let hit = space.ray_box(ray, box) { print(hit.enter) } // 1.5
}
```

Coordinates are at most 1,000,000,000 either way. A function gives `none` for a value beyond that, NaN or a wrong
size; in `space`, the questions with yes or no say `false`.

`use geometry`: exact, `Point { x, y }` with whole numbers.

| | Result |
|---|---|
| `orientation(a, b, c)` | 1 for a left turn (y up), -1 for a right turn, 0 on one line |
| `on_segment(a, b, p)`, `segments_meet(a, b, c, d)` | whether there is a point in common |
| `convex_hull(points)` | the corners, turning left |
| `locate(polygon, p)` | `Inside`, `Outside` or `Boundary` |
| `triangulate(polygon)` | three indices for each triangle; `none` if the polygon touches itself |
| `simplify(line)` | the line without points that change nothing |

`use geometry/plane`: `Vec { x, y }` with f64.

| | Result |
|---|---|
| `squared_distance(p, a, b)` | from a point to a segment |
| `simplify(line, tolerance)` | indices of the points to keep (Douglas-Peucker) |
| `clip(subject, by)` | the common part of two convex polygons |
| `voronoi(sites, low, high)` | the cell of each site in a box |
| `delaunay(points)` | three indices for each triangle |

`use geometry/space`: `Vec { x, y, z }`, `Ray`, `Box`, `Sphere`, `Plane`, `Triangle`, `Segment`, `Capsule`, `Turned` (a box
at any angle).

| | Result |
|---|---|
| `nearest_in_box`, `nearest_on_segment`, `nearest_on_triangle` | the nearest point of a shape |
| `segments_squared_distance(a, b)` | between two segments |
| `boxes_meet`, `box_meets_sphere`, `spheres_meet`, `capsules_meet`, `capsule_meets_sphere`, `turned_meet` | whether they touch |
| `ray_box`, `ray_sphere`, `ray_plane`, `ray_triangle` | where a ray hits, in lengths of its direction |
| `sweep_spheres`, `sweep_boxes` | when moving shapes touch |

`use geometry/convex`: bodies given by their corners, `[space.Vec]`.

| | Result |
|---|---|
| `relation(a, b, tolerance, rounds)` | `Apart`, `Together` or `Unknown` |
| `distance(a, b, tolerance, rounds)` | how far apart, and the nearest points |
| `contact(a, b, tolerance, rounds)` | how deep, and the direction that parts them |
| `triangles_meet(a, b)` | the same as `relation` for two triangles |
| `manifold(a, b, normal, tolerance, most)` | the points where the faces of two bodies touch |
| `update(cache, touches, radius)` | keeps the ids of these points from step to step |
| `sweep(a, b, axes, speed, most)` | when moving bodies touch |

Start with a tolerance of 1e-7 and 64 rounds.

`use geometry/mesh`: triangles that share points. `mesh(points, corners)` makes one; each triangle also has a mark, such
as its material, and each point may have values, such as its place in a texture, which are mixed where an edge is cut.

| | Result |
|---|---|
| `cut(m, plane, mark)` | both parts, closed at the cut with triangles of that mark; `front` gives one part |
| `shatter(m, sites, mark)` | the piece around each site (Voronoi cells) |
| `glass(pane, at, rings, spokes, jitter, seed)` | sites that break a pane as a blow at `at` does |
| `parts(m)` | the connected parts |
| `mass(m)` | volume, area, center and moments of inertia |
| `faults(m)` | open edges, crowded edges and flat triangles |
| `random_points(m, count, seed)` | places inside, each as likely as any other |

`use geometry/hull`: bodies around points in space, found without rounding.

| | Result |
|---|---|
| `hull(points)` | the convex hull as a mesh; `faces(points)` gives indices |
| `box(points)` | a small box around them, turned as it fits |
| `convex_parts(m, cells, most, gap)` | convex bodies that together are about as large as a closed mesh |

`use geometry/delaunay`: triangles between points in the plane and tetrahedra between points in space, without gaps.

| | Result |
|---|---|
| `triangles(points)`, `tetrahedra(points)` | the cells of Delaunay with their neighbours; no point is inside the circle or sphere of another cell |
| `locate(net, p, from)` | the cell around a place and how much each corner counts there |

`use geometry/surface`: quick answers about a mesh that stays as it is. `surface(m)` makes the index.

| | Result |
|---|---|
| `ray(s, r, most)`, `blocked(s, r, most)` | the first triangle on a ray; whether there is one |
| `nearest(s, p)`, `distance(s, p)` | the nearest place on the mesh; how far it is, negative inside |
| `inside(s, p)` | whether a point is in a closed mesh |
| `field(s, low, step, w, h, d)` | the distances on a grid, for `sample`, `slope` and `march` |

`use geometry/sight`: which rooms of a building can be seen, through doors between convex rooms. `rooms(count, doors)`
makes the plan, `seen_from(r, room, eye, view)` answers for one place and `sets(r, effort)` for every pair of rooms at
once. No room that can be seen is left out.

`use geometry/exact`: on which side a point lies, decided without rounding: `turn(a, b, c)` and `in_circle(a, b, c, p)`
in the plane, `side(a, b, c, p)` and `in_sphere(a, b, c, d, p)` in space. Each gives 1, -1, or 0 on the line itself.

```fdg
use geometry/mesh
use geometry/space

fn main() {
	let points = [space.vec(0.0, 0.0, 0.0), space.vec(1.0, 0.0, 0.0), space.vec(0.0, 1.0, 0.0), space.vec(0.0, 0.0, 1.0)]
	let corner = mesh.mesh(points, [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3])
	let level = space.Plane { point: space.vec(0.0, 0.0, 0.5), normal: space.vec(0.0, 0.0, 1.0) }
	if let top = mesh.front(corner, level, 1) {
		if let body = mesh.mass(top) { print(body.volume*48.0) } // 1.0
	}
}
```

Points nearer to each other than 0.00001 count as one. A cut may leave flat triangles, which keep the edges matched. `glass` uses `math.cos`: its last bits may differ between systems.

Run `fledge test` on `geometry.fdg`, `plane.fdg`, `space.fdg`, `convex.fdg` and `mesh.fdg` to check the package. MIT license.
