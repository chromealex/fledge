# n-body of bench/nbody in f32 with numpy.float32 scalars. Argument: steps.
import sys
import numpy as np
f = np.float32
steps = int(sys.argv[1]) if len(sys.argv) > 1 else 5000000
init = [
[0.0, 0.0, 0.0, -0.00038766341, -0.0032753590, 0.000023935734, 39.478416],
    [4.8414316, -1.1603200, -0.10362204, 0.6063264, 2.8119867, -0.025218362, 0.037693676],
    [8.343367, 4.124799, -0.40352342, -1.0107743, 1.8256624, 0.008415761, 0.011286326],
    [12.894370, -15.111151, -0.22330758, 1.0827910, 0.868713, -0.010832637, 0.0017237241],
    [15.379697, -25.919315, 0.17925876, 0.97909075, 0.59469900, -0.034755956, 0.002033687],
]
bodies = [[f(v) for v in b] for b in init]
dt = f(0.01)
def advance(bs):
    for i in range(5):
        a = bs[i]
        for j in range(i + 1, 5):
            b = bs[j]
            dx, dy, dz = a[0] - b[0], a[1] - b[1], a[2] - b[2]
            d2 = dx * dx + dy * dy + dz * dz
            mag = dt / (d2 * np.sqrt(d2))
            mb, ma = b[6] * mag, a[6] * mag
            a[3] -= dx * mb; a[4] -= dy * mb; a[5] -= dz * mb
            b[3] += dx * ma; b[4] += dy * ma; b[5] += dz * ma
    for a in bs:
        a[0] += dt * a[3]; a[1] += dt * a[4]; a[2] += dt * a[5]
def energy(bs):
    e = f(0.0)
    for i in range(5):
        a = bs[i]
        e += f(0.5) * a[6] * (a[3] * a[3] + a[4] * a[4] + a[5] * a[5])
        for j in range(i + 1, 5):
            b = bs[j]
            dx, dy, dz = a[0] - b[0], a[1] - b[1], a[2] - b[2]
            e -= a[6] * b[6] / np.sqrt(dx * dx + dy * dy + dz * dz)
    return e
for _ in range(steps):
    advance(bodies)
print(int(float(energy(bodies)) * 1000000.0))
