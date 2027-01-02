# navigation

Ways for agents and how they move, in [Fledge](https://github.com/chromealex/fledge). Results are the same on every
machine. The package requests no capabilities.

| Module | For |
|---|---|
| `navigation` | ways through a grid of cells with costs |
| `navigation/regions` | the same faster on large grids |
| `navigation/repair` | the way on a grid that changes, without a new search |
| `navigation/agents` | ways for several agents that never meet |
| `navigation/queue` | many ways a bit at a time, the urgent ones first, with ways that stay for the next one |
| `navigation/mesh` | ways over floors of any shape, also one above another |
| `navigation/ground` | makes such a mesh from triangles, with boxes that come and go |
| `navigation/corridor` | follows a way on a mesh, also when the agent is pushed aside |
| `navigation/volume` | ways through free space in three dimensions, also very large |
| `navigation/volume_field` | the next cell in such a space for many agents with the same goals |
| `navigation/volume_regions` | long ways through such a space |
| `navigation/sphere` | ways over a planet |
| `navigation/geodesic` | the cells of a planet alone: middles, neighbours, areas |
| `navigation/sphere_route` | smooth routes over a planet, and agents that follow them |
| `navigation/circles` | the shortest ways between round obstacles, at any angle |
| `navigation/crowd` | agents in the plane that follow ways, keep apart and go around each other, formations |
| `navigation/flock` | groups that fly or swim in three dimensions |

## A grid of cells: `use navigation`

It uses whole numbers only and resolves ties always the same way. Links join any two cells: ladders, doors, teleports.

```fledge
use navigation

fn main() {
	if let g = navigation.grid_of(["11111", "1###1", "111#1", "1#111"]) {
		if let p = navigation.path(g, 0, 18) { print($"{len(p.cells)} cells, cost {p.cost}") }
		let distance = navigation.distances(g, [18])
		print(distance[0])
	}
}
```

- `grid`, `grid_of`, `link`: a grid from costs (0 is blocked, up to 255) or from text, and links; `g.open[n] = false`
  closes a link, `g.cost[y*width+x] = 0` blocks a cell
- `path`, `path_within`: the cheapest way (A*), also only through some cells; `cost_of` checks a way
- `walk`, `go_on`: the same search in parts, to spread it over ticks
- `jump_path`: the same cost, made for large open grids where all cells cost the same (jump point search)
- `free_path`: turns at any angle (Theta*); `sight`, `pull`: straight lines, and a way with fewer turns
- `distances`, `next`: the cost from every cell to the nearest goal and the next cell on the way, for many agents

A step costs 10 times the cost of the cell it enters, a diagonal one 14 times, and it cuts no corner.

## More for grids: `navigation/regions`, `navigation/repair`, `navigation/agents`

```fledge
use navigation
use navigation/agents
use navigation/regions
use navigation/repair

fn main() {
	if let g = navigation.grid_of(["11111", "##1##"]) {
		// two agents pass each other: one steps aside
		let both = [agents.Agent { start: 0, goal: 4 }, agents.Agent { start: 4, goal: 0 }]
		if let p = agents.best(g, both, agents.limits()) { print(p.cost) }
		// a cell closes, then opens again
		if let s = repair.search(g, 0, 4) {
			assert repair.set_cost(s, 3, 0)
			print(repair.cost(s)==none)
			assert repair.set_cost(s, 3, 1)
			print(repair.cost(s)??0)
		}
	}
	if let g = navigation.grid(200, 200, array(40000, 1)) {
		let r = regions.regions(g)
		if let p = regions.path(r, 0, 39999) { print(len(p.cells)>=200) }
	}
}
```

- `regions`: `regions(grid)` prepares the grid, `path` finds a way that may be a little dearer than the cheapest one,
  `route` only its doors. After a change of `cost` call `changed` and `refresh`. Links are not used
- `repair`: `search(grid, start, goal)`, then `cost` or `path` after any number of `set_cost`, `set_open` (links) and
  `move` (the start). The result is always as good as that of a new search. `search_from_start` is for a start that stays
- `queue`: `ask` for ways, `run` once a tick with `Settings.work` as its limit gives the `Answer`s that are ready. After a change of
  the grid call `changed` or `link_changed`. `take` and `found` are for searches on the GPU;
  the answer has `old` if the grid changed in between
- `agents`: `in_turn` is fast and plans one agent after the other, `best` finds the least cost for all and is for a few
  agents. An agent waits, steps or takes a link in each tick; `meeting` checks tracks

## Floors of any shape: `use navigation/mesh`, `navigation/ground`, `navigation/corridor`

```fledge
use navigation/corridor
use navigation/crowd
use navigation/ground
use navigation/mesh

fn main() {
	let a = mesh.vec(0.0, 0.0, 0.0)
	let c = mesh.vec(20.0, 0.0, 20.0)
	let floor = [
		ground.Triangle { a: a, b: mesh.vec(20.0, 0.0, 0.0), c: c, area: 0 },
		ground.Triangle { a: a, b: c, c: mesh.vec(0.0, 0.0, 20.0), area: 0 }
	]
	let wall = ground.Box { low: mesh.vec(9.0, -1.0, 0.0), high: mesh.vec(10.0, 3.0, 15.0), area: -1 }
	if let g = ground.ground(ground.settings(mesh.vec(0.0, -1.0, 0.0), mesh.vec(20.0, 9.0, 20.0)), floor, [wall]) {
		let from = mesh.vec(4.0, 0.0, 4.0)
		let to = mesh.vec(16.0, 0.0, 4.0)
		if let way = mesh.path(g.mesh, from, to, mesh.query()) { print(way.cost>12.0) }
		if let c = corridor.corridor(g.mesh, from, to, mesh.query()) {
			for i in 0..200 { // half a meter towards the next corner
				let next = corridor.corners(g.mesh, c, 1, 0.1)[0]
				let step = mesh.flat(next)-mesh.flat(c.place)
				let far = min(1.0, 0.5/max(crowd.length(step), 0.001))
				if !corridor.move(g.mesh, c, mesh.vec(c.place.x+step.x*far, next.y, c.place.z+step.y*far)) { break }
			}
			print(crowd.length(mesh.flat(c.place)-mesh.flat(to))<0.1)
		}
	}
}
```

`mesh`: y is up. The floors are columns of a grid that the mesh joins to rectangles.

- `mesh(world)`: from functions that say which floors a column has and where an agent can step; `of_heights` from a
  table of heights. After a change call `changed` for the columns and then `refresh`: only the tiles there are built anew
- `path(m, from, to, query)`: the cheapest way that it finds, pulled straight, as legs over the floor with links between
  them. `query()` has the price of each area, closed areas and the distance to walls
- `link`: a jump, ladder or door; `locate`, `height`, `walk`: the rectangle at a point, its height, a straight walk

`ground`: `ground(settings, triangles, boxes)` finds where an agent of some height and width can stand and what it can
climb. `put`, `move`, `erase` change boxes and `rebuild` the triangles; `update` then computes only what is near.

`corridor`: `corners` gives the next corners, `move` follows the agent, `look_ahead` shortens the way, `at_link` and
`take_link` are for links, `smooth` rounds corners.

## Three dimensions: `use navigation/volume`, `navigation/volume_field`, `navigation/volume_regions`

```fledge
use navigation/volume
use navigation/volume_field
use navigation/volume_regions

fn main() {
	if let s = volume.space(1000, 1000, 200, false) {
		volume.set_box(s, volume.cell(50, 0, 0), volume.cell(50, 200, 90), true)
		let from = volume.cell(40, 80, 80)
		let to = volume.cell(60, 80, 80)
		if let p = volume.free_path(s, from, to, 100000, true) { print(len(p.cells)<6) }
		// only so far from the goal as needed
		var area = volume_field.area()
		area.near = 3
		if let f = volume_field.field(s, [to], area) {
			if let n = volume_field.next(f, from) { print(n.cell.z) }
			volume.set(s, volume.cell(50, 80, 80), false)
			print(volume_field.update(f))
			print(volume_field.cost(f, from)??0)
		}
		let r = volume_regions.regions(s)
		if let p = volume_regions.path(r, from, volume.cell(900, 900, 80), 100000, false) { print(p.reached) }
	}
}
```

- `volume`: `space` is free or, for caves, blocked at first; it needs memory only where `set` and `set_box` change it.
  `path` goes to one of 26 neighbours, `free_path` turns at any angle, `sight` and `pull` are as on a grid. All searches
  stop after a number of cells and then give the way to the nearest place they found
- `volume_field`: `field` has the cost from every cell in an area to the nearest goal, `next` the next cell. After a
  change `update` computes only what depends on it
- `volume_regions`: `path` goes from brick to brick of 8 by 8 by 8 cells. The way may be a little dearer, but it is found
  much faster if it is long. After a change nothing has to be called
- `cell_at`, `center`: from points of the world to cells and back; `link` as on a grid

## A planet: `use navigation/sphere`, `navigation/sphere_route`

```fledge
use navigation/flock
use navigation/sphere
use navigation/sphere_route

fn main() {
	if let s = sphere.sphere(32) {
		let from = sphere.cell_at(s, flock.vec(1.0, 0.0, 0.2))
		let to = sphere.cell_at(s, flock.vec(-1.0, 0.5, 0.0))
		s.grid.cost[sphere.cell_at(s, flock.vec(0.0, 1.0, 0.0))] = 0
		if let p = sphere.path(s, from, to, 1000000) {
			let r = sphere_route.route(s, sphere.pull(s, p, 64), 0.05)
			let how = sphere_route.rules(s, 1.0)
			var agent = r.start
			var progress = 0.0
			for i in 0..1000 {
				let f = sphere_route.follow(r, agent, progress, how)
				if f.arrived { break }
				progress = f.progress
				agent = sphere_route.moved(agent, f.heading, 0.01)
			}
			print(sphere.cell_at(s, agent)==to)
		}
	}
}
```

- `sphere(n)` has 10*n*n+2 cells, hexagons and twelve pentagons of nearly the same size. `s.grid.cost` has their costs,
  0 is blocked; links are added to `s.grid`
- `cube(n)` has n*n square cells on each of six sides, for a world that is made of square pieces. All below works on it too. A
  diagonal step needs both cells beside it open
- `navigation/geodesic` has the cells of `sphere` alone, in whole numbers: `sphere(n)` with the middles, neighbours and areas,
  `cell_under` for a direction, `chord` between two of them
- `path`, `distances`, `next`, `sight`, `pull`: as on a grid; `walk` gives the cells on the shortest arc. `levels` and
  `far_path` find long ways faster, call `refresh` after a change
- `sphere_route`: `route` makes round turns of a radius where there is space, `at` gives a place on it, `follow` tells an
  agent where to go next and when it is lost, has arrived or can take a link

## Round obstacles: `use navigation/circles`

For a field of trees, pillars or units that stand still: no grid and no mesh, only circles.

```fledge
use navigation/circles
use navigation/crowd

fn main() {
	let trees = [circles.Round { centre: crowd.vec(0.0, 0.0), radius: 2.0 }, circles.Round { centre: crowd.vec(6.0, 1.0), radius: 1.0 }]
	let r = circles.rounds(trees, 0.5, []) // an agent with the radius 0.5
	let from = crowd.vec(-6.0, 0.0)
	if let way = circles.path(r, from, crowd.vec(12.0, 0.0)) {
		print(len(way.steps), way.length)
		print(circles.corners(r, way, from, 0.05)) // for crowd.follow
	}
}
```

- `rounds(circles, gap, links)`: prepares the ways once for all agents that keep `gap` away from the circles. It takes time with
  the third power of the number of circles, so use it for up to a few hundred of them
- `path(rounds, from, to)`: the shortest way. Its steps are straight lines, arcs around a circle and links; none if there is no
  way or an end is inside of a circle. Circles that touch each other can be passed at the point where they touch
- `corners(rounds, path, from, error)`: the way as points, which go around each arc outside of it by at most `error`
- `clear(rounds, a, b)`: whether a straight line cuts no circle
- a `Link` is a door, a jump or a teleport between two points; `rounds.links[i].open` may be changed at any time

## Crowds: `use navigation/crowd`

```fledge
use navigation/crowd

fn main() {
	let agents = map([0.0, 8.0], x => crowd.Agent { place: crowd.vec(x, 0.0), velocity: crowd.vec(0.0, 0.0), radius: 0.5, speed: 2.0, acceleration: 8.0 })
	let goals = [crowd.vec(8.0, 0.1), crowd.vec(0.0, 0.0)]
	for step in 0..100 {
		let near = crowd.neighbours(agents, 5.0)
		let wishes = map(range(0, len(agents)), i => crowd.avoid(agents, i, near[i], crowd.follow(agents[i], [goals[i]], 1.0), 2.0, 0.1))
		for i in 0..len(agents) { agents[i] = crowd.moved(agents[i], wishes[i], 0.1) }
	}
	print(crowd.length(agents[0].place-goals[0])<0.1)
}
```

- `neighbours(agents, distance)`: for each agent the others that are near
- `follow(agent, corners, slow)`: the velocity along the way that is left; `towards` gives only the direction
- `spread(agents, i, near, wish, distance, strength)`: away from the others
- `avoid(agents, i, near, wish, horizon, time)`: around the others without touching them (ORCA). For things that do not give
  way, use `allowed` with lines from `limit` and a share of 1.0
- `moved(agent, wish, time)`: the agent after a step
- `offset(shape, i, n, space)`, `slot(place, direction, offset)`: places in a `Line`, `Box`, `Wedge` or `Loose` formation

## Flocks: `use navigation/flock`

- `steer(birds, i, others, goal, push, rules)`: the acceleration of a bird; `rules()` gives values to start with
- `slot(leader, forward, offset)`: a place in a formation around a leader that may climb or dive

MIT license.
