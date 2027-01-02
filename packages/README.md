# Packages of algorithms

Written in Fledge alone, without capabilities. Each folder is a complete package (`spec/packages.md`) with its own
README and tests; `tests/algorithms.sh` checks all of them. They are EXPERIMENTAL and not in the index yet.

- [grid](grid/README.md): distances, connected parts and more on 2D and 3D grids
- [noise](noise/README.md): value, gradient, simplex and other noise in 2D and 3D
- [sampling](sampling/README.md): points that cover a square or a box evenly: sequences, strata, Poisson disks
- [gametree](gametree/README.md): good moves in games of two sides: alpha-beta and Monte Carlo tree search
- [graphs](graphs/README.md): walks, cheapest ways, connected parts and more
- [geometry](geometry/README.md): hulls, triangulation, clipping, Voronoi cells, rays, cutting and breaking meshes, solid bodies, curves and SVG outlines
- [spatial](spatial/README.md): indexes that find boxes and points in space
- [planning](planning/README.md): plans of actions (GOAP), tasks that split into smaller ones (HTN), behavior trees
- [linear](linear/README.md): vectors, quaternions and matrices of `fixed.Q32`, equations, curves, numeric methods
- [navigation](navigation/README.md): ways for agents on grids, floors of any shape, in three dimensions, between round obstacles and over planets, crowds and formations
- [bignum](bignum/README.md): numbers without a limit for games where money grows without end
- [glyphs](glyphs/README.md): reads TrueType and OpenType fonts and draws their glyphs
- [zstd](zstd/README.md): reads and writes the format of zstd
- [decimate](decimate/README.md): meshes with fewer triangles, for levels of detail
- [unwrap](unwrap/README.md): lays meshes flat on sheets, for light maps and baked textures
- [box3d](box3d/README.md): rigid bodies in 3D: shapes, joints, rays, characters, recordings; a port of Box3D
- [atlas](atlas/README.md): places many pictures on the pages of a texture atlas, as rectangles or by their shape
- [text_direction](text_direction/README.md): right-to-left text: Arabic letters that join, the order of a line
- [digests](digests/README.md): SHA-256, CRC-32, Adler-32, base64 and hex of bytes, without a library of C
- [number_index](number_index/README.md): a table of numbers that is filled anew again and again without new memory
- [short_float](short_float/README.md): an f32 as text with nine digits, as `%.9g` of C

Install one from its folder of the repository of Fledge, which pins the commit in fledge.lock:

```sh
fledge add https://github.com/chromealex/fledge --path packages/grid
```
