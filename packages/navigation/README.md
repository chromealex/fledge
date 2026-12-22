# navigation

Ways for agents and how they move, in [Fledge](https://github.com/chromealex/fledge). Results are the same on every
machine. The package requests no capabilities.

| Module | For |
|---|---|
| `navigation` | ways through a grid of cells with costs |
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
- `jump_path`: the same cost, made for large open grids where all cells cost the same (jump point search)
- `free_path`: turns at any angle (Theta*); `sight`, `pull`: straight lines, and a way with fewer turns
- `distances`, `next`: the cost from every cell to the nearest goal and the next cell on the way, for many agents

A step costs 10 times the cost of the cell it enters, a diagonal one 14 times, and it cuts no corner.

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
