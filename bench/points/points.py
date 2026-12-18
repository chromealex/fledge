# N points {x, y, z, mass} in a list, moved K times; see points.fdg.
import sys
from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Point:
    x: float
    y: float
    z: float
    mass: float


def moved(p, dt):
    return Point(p.x + dt * p.y, p.y - dt * p.x, p.z * 0.999 + dt, p.mass)


def weighted(p):
    return Point(p.x * p.mass, p.y * p.mass, p.z * p.mass, p.mass)


def add(a, b):
    return Point(a.x + b.x, a.y + b.y, a.z + b.z, a.mass + b.mass)


def dist2(a, b):
    dx, dy, dz = a.x - b.x, a.y - b.y, a.z - b.z
    return dx * dx + dy * dy + dz * dz


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000000
    k = int(sys.argv[2]) if len(sys.argv) > 2 else 50
    pts = []
    s = 42
    for i in range(n):
        s = (s * 1103515245 + 12345) % 2147483648
        x = (s % 20000) / 100.0 - 100.0
        s = (s * 1103515245 + 12345) % 2147483648
        y = (s % 20000) / 100.0 - 100.0
        s = (s * 1103515245 + 12345) % 2147483648
        pts.append(Point(x, y, (s % 1000) / 100.0, 1.0 + float(i % 7)))
    near = 0
    total = Point(0.0, 0.0, 0.0, 0.0)
    for _ in range(k):
        total = Point(0.0, 0.0, 0.0, 0.0)
        for i in range(n):
            p = moved(pts[i], 0.01)
            pts[i] = p
            total = add(total, weighted(p))
        c = Point(total.x / total.mass, total.y / total.mass, total.z / total.mass, total.mass)
        for p in pts:
            if dist2(p, c) < 2500.0:
                near += 1
    print(near, int(total.x / total.mass * 1e6), int(total.z / total.mass * 1e6))


main()
