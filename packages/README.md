# Packages of algorithms

Written in Fledge alone, without capabilities. Each folder is a complete package (`spec/packages.md`) with its own
README and tests; `tests/algorithms.sh` checks all of them. They are EXPERIMENTAL and not in the index yet.

- [grid](grid/README.md): distances, connected parts and more on 2D and 3D grids
- [noise](noise/README.md): value, gradient, simplex and other noise in 2D and 3D
- [sampling](sampling/README.md): points that cover a square or a box evenly: sequences, strata, Poisson disks
- [gametree](gametree/README.md): good moves in games of two sides: alpha-beta and Monte Carlo tree search
- [graphs](graphs/README.md): walks, cheapest ways, connected parts and more
- [geometry](geometry/README.md): hulls, triangulation, clipping, Voronoi cells, rays, cutting and breaking meshes
- [spatial](spatial/README.md): indexes that find boxes and points in space
- [planning](planning/README.md): plans of actions (GOAP), tasks that split into smaller ones (HTN), behavior trees
- [linear](linear/README.md): vectors, quaternions and matrices of `fixed.Q32`, equations, curves, numeric methods
- [navigation](navigation/README.md): ways for agents on grids, floors of any shape, in three dimensions and over planets, crowds and formations
- [bignum](bignum/README.md): numbers without a limit for games where money grows without end
- [glyphs](glyphs/README.md): reads TrueType and OpenType fonts and draws their glyphs
- [zstd](zstd/README.md): reads and writes the format of zstd
- [decimate](decimate/README.md): meshes with fewer triangles, for levels of detail
- [unwrap](unwrap/README.md): lays meshes flat on sheets, for light maps and baked textures

Install one from its folder of the repository of Fledge, which pins the commit in fledge.lock:

```sh
fledge add https://github.com/chromealex/fledge --path packages/grid
```
