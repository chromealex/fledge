# Packages of algorithms

Written in Fledge alone, without capabilities. Each folder is a complete package (`spec/packages.md`) with its own
README and tests; `tests/algorithms.sh` checks all of them. They are EXPERIMENTAL and not in the index yet.

- [grid](grid/README.md): distances, connected parts and more on 2D and 3D grids
- [noise](noise/README.md): value, gradient, simplex and other noise in 2D and 3D
- [graphs](graphs/README.md): walks, cheapest ways, connected parts and more
- [geometry](geometry/README.md): hulls, triangulation, clipping, Voronoi cells, rays
- [spatial](spatial/README.md): indexes that find boxes and points in space
- [planning](planning/README.md): plans of actions (GOAP), tasks that split into smaller ones (HTN), behavior trees
- [navigation](navigation/README.md): ways for agents on grids and on floors of any shape, crowds and formations

Install one from its folder of the repository of Fledge, which pins the commit in fledge.lock:

```sh
fledge add https://github.com/chromealex/fledge --path packages/grid
```
