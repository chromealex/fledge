// n-body of bench/nbody in f32: Float32Array storage, Math.fround after each operation. Argument: steps.
const f = Math.fround;
const steps = process.argv[2] ? parseInt(process.argv[2]) : 5000000;
const init = [
[0.0, 0.0, 0.0, -0.00038766341, -0.0032753590, 0.000023935734, 39.478416],
    [4.8414316, -1.1603200, -0.10362204, 0.6063264, 2.8119867, -0.025218362, 0.037693676],
    [8.343367, 4.124799, -0.40352342, -1.0107743, 1.8256624, 0.008415761, 0.011286326],
    [12.894370, -15.111151, -0.22330758, 1.0827910, 0.868713, -0.010832637, 0.0017237241],
    [15.379697, -25.919315, 0.17925876, 0.97909075, 0.59469900, -0.034755956, 0.002033687],
];
const n = 5, x = new Float32Array(n), y = new Float32Array(n), z = new Float32Array(n);
const vx = new Float32Array(n), vy = new Float32Array(n), vz = new Float32Array(n), m = new Float32Array(n);
init.forEach((b, i) => { [x[i], y[i], z[i], vx[i], vy[i], vz[i], m[i]] = b; });
const dt = f(0.01);
function advance() {
    for (let i = 0; i < n; i++) {
        for (let j = i + 1; j < n; j++) {
            const dx = f(x[i] - x[j]), dy = f(y[i] - y[j]), dz = f(z[i] - z[j]);
            const d2 = f(f(f(dx * dx) + f(dy * dy)) + f(dz * dz));
            const mag = f(dt / f(d2 * f(Math.sqrt(d2))));
            const mb = f(m[j] * mag), ma = f(m[i] * mag);
            vx[i] -= f(dx * mb); vy[i] -= f(dy * mb); vz[i] -= f(dz * mb);
            vx[j] += f(dx * ma); vy[j] += f(dy * ma); vz[j] += f(dz * ma);
        }
    }
    for (let i = 0; i < n; i++) { x[i] += f(dt * vx[i]); y[i] += f(dt * vy[i]); z[i] += f(dt * vz[i]); }
}
function energy() {
    let e = 0;
    for (let i = 0; i < n; i++) {
        e = f(e + f(f(f(0.5) * m[i]) * f(f(f(vx[i] * vx[i]) + f(vy[i] * vy[i])) + f(vz[i] * vz[i]))));
        for (let j = i + 1; j < n; j++) {
            const dx = f(x[i] - x[j]), dy = f(y[i] - y[j]), dz = f(z[i] - z[j]);
            e = f(e - f(f(m[i] * m[j]) / f(Math.sqrt(f(f(f(dx * dx) + f(dy * dy)) + f(dz * dz))))));
        }
    }
    return e;
}
for (let i = 0; i < steps; i++) advance();
console.log(Math.trunc(energy() * 1000000));
