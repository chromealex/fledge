import kotlin.math.sqrt

class Body(var x: Double, var y: Double, var z: Double, var vx: Double, var vy: Double, var vz: Double, val m: Double)

fun advance(bodies: Array<Body>, dt: Double) {
    for (i in bodies.indices) {
        val a = bodies[i]
        for (j in i + 1 until bodies.size) {
            val b = bodies[j]
            val dx = a.x - b.x
            val dy = a.y - b.y
            val dz = a.z - b.z
            val d2 = dx * dx + dy * dy + dz * dz
            val mag = dt / (d2 * sqrt(d2))
            val mb = b.m * mag
            val ma = a.m * mag
            a.vx -= dx * mb
            a.vy -= dy * mb
            a.vz -= dz * mb
            b.vx += dx * ma
            b.vy += dy * ma
            b.vz += dz * ma
        }
    }
    for (a in bodies) {
        a.x += dt * a.vx
        a.y += dt * a.vy
        a.z += dt * a.vz
    }
}

fun energy(bodies: Array<Body>): Double {
    var e = 0.0
    for (i in bodies.indices) {
        val a = bodies[i]
        e += 0.5 * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz)
        for (j in i + 1 until bodies.size) {
            val b = bodies[j]
            val dx = a.x - b.x
            val dy = a.y - b.y
            val dz = a.z - b.z
            e -= a.m * b.m / sqrt(dx * dx + dy * dy + dz * dz)
        }
    }
    return e
}

fun main() {
    val bodies = arrayOf(
        Body(0.0, 0.0, 0.0, -0.0003876634071992132, -0.0032753590371765707, 2.3935734080003e-05, 39.47841760435743),
        Body(4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949),
        Body(8.34336671824458, 4.124798564124305, -0.4035234171143214, -1.0107743461771466, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767),
        Body(12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112),
        Body(15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.979090732243898, 0.5946989986476762, -0.034755955504078104, 0.0020336868699246304),
    )
    repeat(5_000_000) { advance(bodies, 0.01) }
    println((energy(bodies) * 1e9).toLong())
}
