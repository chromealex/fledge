# geometry

Geometry in [Fledge](https://github.com/chromealex/fledge): hulls, triangulation, clipping, Voronoi cells, rays,
shapes that meet or move, how far apart or how deep in each other convex bodies are, and meshes cut or broken to pieces.
The results are the same on every machine, also those with f64, except where it says so below. The package requests no capabilities.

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

`use geometry/hull`: exact, `Point { x, y, z }` with whole numbers up to 131072 either way.

| | Result |
|---|---|
| `hull(points)` | the triangles and corners of the convex hull; `none` if all points are in one plane |
| `planes(points, hull)`, `volume(points, hull)` | the planes around it, each once; 6 times its volume |

`use geometry/parts`: a body of any shape as a few convex ones, for physics.

| | Result |
|---|---|
| `cubes(corners, triangles, low, side, x, y, z)` | a closed mesh as a grid of small cubes |
| `parts(cubes, settings)` | the hulls of its parts; `settings()` says how much empty space they may hold and how many there may be |

`use geometry/fit`: `turned(points)` gives a small turned box around points, never larger than the plain one.
`use geometry/ball`: the smallest ball around points (`smallest`), a quicker one (`quick`), balls around balls (`both`, `around`).

`use geometry/distance`: how far points are from the surface of a closed mesh, negative inside.

| | Result |
|---|---|
| `surface(points, corners)` | the triangles in a tree, for the others |
| `signed(surface, x, y, z)`, `squared(…, most)`, `inside(…)` | the distance of a point, its square without the side, the side |
| `grid(surface, Grid { … })` | the distances of all points of a grid, each found with the help of the one beside it |
| `normals(points, corners)` | the ways out of each face, edge and corner, which tell the side of a point quickly |

`use geometry/rooms`: what can be seen through doors and windows, for buildings and caves.

| | Result |
|---|---|
| `rooms(count, gates)` | rooms and the polygons between them, for the others |
| `seen(rooms, room, eye, view, most)` | the rooms that an eye sees |
| `sets(rooms, settings())` | for each room those that can be seen from any place in it: `sees`, `seen_from`, `pack`, `unpack` |

`use geometry/exact`: the sign of `turn(a, b, c)`, `side(a, b, c, d)` and `sphere(a, b, c, d, e)` without any error, for `Spot { x, y, z }` with f64.

`use geometry/delaunay`: triangulations with exact decisions, for many points.

| | Result |
|---|---|
| `plane(points)` | the triangles of points with whole coordinates up to 1048576 either way |
| `space(points)` | the tetrahedra of points in space with the ones beside each, `failure` if all are on one plane |
| `find(points, cells, sides, p, hint)` | the tetrahedron at a place and the weights of its corners, or the nearest side |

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
| `sweep_spheres`, `sweep_boxes`, `sweep_rounded` | when moving shapes touch; the last one is a box with round edges |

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

`use geometry/outline`: `around(seen, w, h, corners, saving, units)` gives a convex polygon with few corners around the pixels of a
picture that can be seen, and `area(polygon)` its area.

`use geometry/solids`, and the modules below it: tools that build models. They have `Vec3 { x, y, z }` with f32, as graphics
cards have it, and triangles as three corners or three indices each. They are not for every frame.

| | Result |
|---|---|
| `solids.combine(a, b, operation)` | two closed bodies together (0), the first without the second (1), what they share (2) |
| `solids.half(corners, axis, at, side, slack)` | the part on one side of a plane, ready to be joined with its mirror image |
| `solids.cells(low, high, sites)` | the Voronoi cells of a box, with the neighbour behind each side |
| `mesh_edit.weld`, `coarsen`, `net` | joins vertices that are near; the neighbours, border and normals of each point |
| `mesh_edit.choose`, `extrude`, `solidify` | picks triangles, pulls them out with walls, gives a surface a thickness |
| `bevel.bevel(places, uv, corners, style)` | sharp edges become flat or round strips |
| `rounding.subdivide(places, corners, levels)` | a smooth surface (Loop) |
| `rounding.chamfer(places, corners, amount)` | a convex body without its edges |
| `curves.curve(points, style)` | lines with round corners, Catmull-Rom, Bezier, circles; at equal distances, or beside the curve |
| `curves.sweep`, `loft`, `lathe` | the surface of an outline that moves along a path, blends into others or turns around y |
| `contours.drawing(tolerance)` | collects closed outlines from `line`, `quadratic`, `cubic` and `arc`, moved by an `Affine` |
| `svg.outlines_of(svg, width, height, tolerance, skipped)` | the filled shapes of an SVG document; `skipped` counts what was left out |
| `caps.plan(points, ends, eps, bevel, smooth)` | which outlines are holes, the triangles inside, and the outlines moved inwards for a bevel |

```fdg
use geometry/caps
use geometry/svg

fn show() -> ! {
	let skipped = array(svg.KINDS, 0)
	let logo = svg.outlines_of("<svg><path d='M0 0h9v9H0zM3 3v3h3V3z'/></svg>", 0.0, 1.0, 0.001, skipped)?
	let plan = caps.plan(logo.points, logo.ends, 0.00001, 0.0, 0.9)?
	print($"{plan.holes} hole, {len(plan.caps)/3} triangles") // 1 hole, 8 triangles
}

fn main() {
	match show() {
		ok(_) => {}
		err(e) => print(e)
	}
}
```

A body that is too large for them, or is not closed where it must be, is an error.

In `geometry/mesh`, points nearer to each other than 0.00001 count as one. A cut may leave flat triangles, which keep the edges matched. `glass`, `curves`, `contours` and `svg` use
`math.cos` and others like it: their last bits may differ between systems.

Run `fledge test` on each file to check the package. MIT license.
