# navigation

Ways through a grid of cells with costs, in [Fledge](https://github.com/chromealex/fledge). It uses whole numbers only and
resolves ties always the same way, so a way is the same on every machine. Links join any two cells: ladders, doors,
teleports.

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
