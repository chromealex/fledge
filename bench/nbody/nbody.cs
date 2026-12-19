Body[] bodies =
[
    new(0, 0, 0, -0.0003876634071992132, -0.0032753590371765707, 2.3935734080003e-05, 39.47841760435743),
    new(4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949),
    new(8.34336671824458, 4.124798564124305, -0.4035234171143214, -1.0107743461771466, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767),
    new(12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112),
    new(15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.979090732243898, 0.5946989986476762, -0.034755955504078104, 0.0020336868699246304),
];
for (int s = 0; s < 5_000_000; s++)
    Advance(bodies, 0.01);
Console.WriteLine((long)(Energy(bodies) * 1e9));

static void Advance(Body[] bodies, double dt)
{
    for (int i = 0; i < bodies.Length; i++)
    {
        ref Body a = ref bodies[i];
        for (int j = i + 1; j < bodies.Length; j++)
        {
            ref Body b = ref bodies[j];
            double dx = a.X - b.X, dy = a.Y - b.Y, dz = a.Z - b.Z;
            double d2 = dx * dx + dy * dy + dz * dz;
            double mag = dt / (d2 * Math.Sqrt(d2));
            double mb = b.M * mag, ma = a.M * mag;
            a.Vx -= dx * mb;
            a.Vy -= dy * mb;
            a.Vz -= dz * mb;
            b.Vx += dx * ma;
            b.Vy += dy * ma;
            b.Vz += dz * ma;
        }
    }
    foreach (ref Body a in bodies.AsSpan())
    {
        a.X += dt * a.Vx;
        a.Y += dt * a.Vy;
        a.Z += dt * a.Vz;
    }
}

static double Energy(Body[] bodies)
{
    double e = 0;
    for (int i = 0; i < bodies.Length; i++)
    {
        ref Body a = ref bodies[i];
        e += 0.5 * a.M * (a.Vx * a.Vx + a.Vy * a.Vy + a.Vz * a.Vz);
        for (int j = i + 1; j < bodies.Length; j++)
        {
            ref Body b = ref bodies[j];
            double dx = a.X - b.X, dy = a.Y - b.Y, dz = a.Z - b.Z;
            e -= a.M * b.M / Math.Sqrt(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}

struct Body(double x, double y, double z, double vx, double vy, double vz, double m)
{
    public double X = x, Y = y, Z = z, Vx = vx, Vy = vy, Vz = vz, M = m;
}
