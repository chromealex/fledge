# vector workloads in plain Python with a small Vec3 class and 4x4 lists; see vec.fdg.
import math, sys


class V3:
    __slots__ = ("x", "y", "z")

    def __init__(s, x, y, z):
        s.x, s.y, s.z = x, y, z

    def __add__(a, b): return V3(a.x + b.x, a.y + b.y, a.z + b.z)
    def __sub__(a, b): return V3(a.x - b.x, a.y - b.y, a.z - b.z)
    def __mul__(a, s): return V3(a.x * s, a.y * s, a.z * s)
    def dot(a, b): return a.x * b.x + a.y * b.y + a.z * b.z
    def cross(a, b): return V3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)

    def normalize(a):
        l = math.sqrt(a.dot(a))
        return a if l == 0 else a * (1.0 / l)


def matmul(a, b):
    return [a[0 * 4 + k] * b[c * 4 + 0] + a[1 * 4 + k] * b[c * 4 + 1] + a[2 * 4 + k] * b[c * 4 + 2] + a[3 * 4 + k] * b[c * 4 + 3]
            for c in range(4) for k in range(4)]


def rotation(x, y, z, w):
    x2, y2, z2 = x + x, y + y, z + z
    xx, xy, xz, yy, yz, zz = x * x2, x * y2, x * z2, y * y2, y * z2, z * z2
    wx, wy, wz = w * x2, w * y2, w * z2
    return [1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1]


def look_at(eye, target, up):
    f = (target - eye).normalize()
    s = f.cross(up).normalize()
    u = s.cross(f)
    return [s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -s.dot(eye), -u.dot(eye), f.dot(eye), 1]


def particles(n, steps):
    pos = [V3(i * 0.001, 1.0 + i * 0.0001, -i * 0.002) for i in range(n)]
    vel = [V3(1.0, i * 0.0003, 0.5) for i in range(n)]
    g, dt = V3(0.0, -9.81, 0.0), 0.001
    for _ in range(steps):
        for i in range(n):
            v = vel[i] + g * dt
            v = v - v.normalize() * (0.01 * dt * v.dot(v))
            p = pos[i] + v * dt
            if p.y < 0:
                p, v = V3(p.x, -p.y, p.z), V3(v.x, -v.y * 0.9, v.z)
            vel[i], pos[i] = v, p
    s = V3(0.0, 0.0, 0.0)
    for p in pos:
        s = s + p
    print(int(s.x * 1000.0), int(s.y * 1000.0), int(s.z * 1000.0))


def transform(n, frames):
    pts = [V3(i * 0.0001 - 5.0, (i % 100) * 0.1 - 5.0, (i % 37) * 0.2 - 3.0) for i in range(n)]
    axis = V3(0.3, 1.0, 0.2).normalize()
    t0, r0 = 1.0 / math.tan(0.5), 1.0 / (0.1 - 100.0)
    proj = [t0 / (16.0 / 9.0), 0, 0, 0, 0, t0, 0, 0, 0, 0, (0.1 + 100.0) * r0, -1, 0, 0, 2.0 * 0.1 * 100.0 * r0, 0]
    acc = 0.0
    for fr in range(frames):
        t = fr * 0.01
        s = math.sin(t * 0.5)
        model = matmul([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.0, 0.0, -10.0 - t, 1], rotation(axis.x * s, axis.y * s, axis.z * s, math.cos(t * 0.5)))
        view = look_at(V3(t, 2.0, 5.0), V3(0.0, 0.0, -10.0), V3(0.0, 1.0, 0.0))
        a = matmul(proj, matmul(view, model))
        for p in pts:
            x = a[0] * p.x + a[4] * p.y + a[8] * p.z + a[12]
            y = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13]
            z = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14]
            w = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15]
            if w != 1.0 and w != 0.0:
                x, y, z = x / w, y / w, z / w
            acc += x + y + z
    print(int(acc * 1000.0))


if __name__ == "__main__":
    (particles if sys.argv[1] == "particles" else transform)(int(sys.argv[2]), int(sys.argv[3]))
