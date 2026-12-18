struct Body {
    var x, y, z, vx, vy, vz, m: Double
}

func advance(_ bodies: inout [Body], _ dt: Double) {
    for i in bodies.indices {
        for j in (i + 1)..<bodies.count {
            let dx = bodies[i].x - bodies[j].x
            let dy = bodies[i].y - bodies[j].y
            let dz = bodies[i].z - bodies[j].z
            let d2 = dx * dx + dy * dy + dz * dz
            let mag = dt / (d2 * d2.squareRoot())
            let mb = bodies[j].m * mag
            let ma = bodies[i].m * mag
            bodies[i].vx -= dx * mb
            bodies[i].vy -= dy * mb
            bodies[i].vz -= dz * mb
            bodies[j].vx += dx * ma
            bodies[j].vy += dy * ma
            bodies[j].vz += dz * ma
        }
    }
    for i in bodies.indices {
        bodies[i].x += dt * bodies[i].vx
        bodies[i].y += dt * bodies[i].vy
        bodies[i].z += dt * bodies[i].vz
    }
}

func energy(_ bodies: [Body]) -> Double {
    var e = 0.0
    for (i, a) in bodies.enumerated() {
        e += 0.5 * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz)
        for b in bodies[(i + 1)...] {
            let dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z
            e -= a.m * b.m / (dx * dx + dy * dy + dz * dz).squareRoot()
        }
    }
    return e
}

// in a function: top-level variables of main.swift are globals, which Swift checks on every access
func main() {
    var bodies = [
        Body(x: 0, y: 0, z: 0, vx: -0.0003876634071992132, vy: -0.0032753590371765707, vz: 2.3935734080003e-05, m: 39.47841760435743),
        Body(x: 4.841431442464721, y: -1.1603200440274284, z: -0.10362204447112311, vx: 0.606326392995832, vy: 2.81198684491626, vz: -0.02521836165988763, m: 0.03769367487038949),
        Body(x: 8.34336671824458, y: 4.124798564124305, z: -0.4035234171143214, vx: -1.0107743461771466, vy: 1.8256623712304119, vz: 0.008415761376584154, m: 0.011286326131968767),
        Body(x: 12.894369562139131, y: -15.111151401698631, z: -0.22330757889265573, vx: 1.0827910064415354, vy: 0.8687130181696082, vz: -0.010832637401363636, m: 0.0017237240570597112),
        Body(x: 15.379697114850917, y: -25.919314609987964, z: 0.17925877295037118, vx: 0.979090732243898, vy: 0.5946989986476762, vz: -0.034755955504078104, m: 0.0020336868699246304),
    ]
    for _ in 0..<5_000_000 {
        advance(&bodies, 0.01)
    }
    print(Int64(energy(bodies) * 1e9))
}

main()
