# graphs

Graph algorithms in [Fledge](https://github.com/chromealex/fledge): walks, cheapest ways, connected parts,
cuts, spanning forests and flows. Integers only, and ties always resolve the same way, so the results are the
same on every machine. The package requests no capabilities.

```fdg
use graphs

fn main() {
	let roads = [
		[graphs.Edge { to: 1, cost: 7 }, graphs.Edge { to: 2, cost: 1 }],   // from 0
		[],                                                                 // from 1
		[graphs.Edge { to: 1, cost: 2 }],                                   // from 2
	]
	if let p = graphs.dijkstra(roads, 0) {
		print(p.distance[1])                                       // 3
		for v in graphs.path(p, 0, 1)??[] { print(v) }             // 0, 2, 1
	}
}
```

Vertices are numbered from zero. Every function gives `none` for an edge, vertex or cost that is not valid.

A graph is a list for each vertex: `[[int]]`, where its edges lead.

| | Result |
|---|---|
| `bfs(g, start)` | `Paths` with the fewest edges |
| `dfs(g, start)` | the vertices in the order of a depth-first walk |
| `topological(g)` | every vertex before those its edges lead to; `none` for a cycle |
| `weak_components(g)` | the smallest vertex of each vertex's part, edges counted both ways |
| `strong_components(g)` | the same for parts in which all reach all |

With costs it is `[[Edge]]`, `Edge { to, cost }`, no cost below zero.

| | Result |
|---|---|
| `dijkstra(g, start)` | `Paths` with the lowest cost |
| `a_star(g, start, goal, guess)` | the same up to `goal`; `guess(v)` must not be above the true cost from v |
| `nearest(g, sources, most)` | the cheapest `Source { vertex, cost, id }` of each vertex, up to cost `most` |
| `path(p, start, goal)` | the vertices on the way; `none` if there is no way |

`Paths` has `distance`, which is `INFINITE` where there is no way, and `parent`, or -1.

The others take the number of vertices and a list, `Link { from, to, cost }` or `Pipe { from, to, capacity, cost }`.

| | Result |
|---|---|
| `bellman_ford(n, links, start)` | cheapest ways with costs below zero, and `negative_cycle` |
| `all_pairs(n, links)` | the same between all vertices, at most 1024: `distance[u*n+v]` |
| `cuts(n, links)` | the `bridges` (indices of links) and `vertices` without which a network falls apart |
| `spanning_forest(n, links)` | the cheapest links that hold everything together |
| `max_flow(n, pipes, source, sink)` | the largest flow, and what goes through each pipe |
| `min_cost_flow(n, pipes, source, sink)` | the cheapest among the largest flows |
| `flow(n, pipes, source, sink, cheapest, most, rounds)` | either of them with a limit on units and work |

`cuts` and `spanning_forest` take links as having no direction. A capacity is at most 1,000,000,000 and the cost
of a unit at most 1,000,000 either way.

Run `fledge test graphs.fdg` to check the package. MIT license.
