# N points as four columns x, y, z, mass, moved K times; see points.fdg.
import sys


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000000
    k = int(sys.argv[2]) if len(sys.argv) > 2 else 50
    x, y, z, m = [0.0] * n, [0.0] * n, [0.0] * n, [0.0] * n
    s = 42
    for i in range(n):
        s = (s * 1103515245 + 12345) % 2147483648
        x[i] = (s % 20000) / 100.0 - 100.0
        s = (s * 1103515245 + 12345) % 2147483648
        y[i] = (s % 20000) / 100.0 - 100.0
        s = (s * 1103515245 + 12345) % 2147483648
        z[i] = (s % 1000) / 100.0
        m[i] = 1.0 + float(i % 7)
    near = 0
    sx = sz = sm = 0.0
    for _ in range(k):
        sx = sy = sz = sm = 0.0
        for i in range(n):
            x2, y2, z2 = x[i] + 0.01 * y[i], y[i] - 0.01 * x[i], z[i] * 0.999 + 0.01
            x[i], y[i], z[i] = x2, y2, z2
            sx += x2 * m[i]
            sy += y2 * m[i]
            sz += z2 * m[i]
            sm += m[i]
        cx, cy, cz = sx / sm, sy / sm, sz / sm
        for i in range(n):
            dx, dy, dz = x[i] - cx, y[i] - cy, z[i] - cz
            if dx * dx + dy * dy + dz * dz < 2500.0:
                near += 1
    print(near, int(sx / sm * 1e6), int(sz / sm * 1e6))


main()
