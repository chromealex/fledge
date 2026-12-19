fun main() {
    val n = 800
    val a = DoubleArray(n * n) { (it % 7).toDouble() }
    val b = DoubleArray(n * n) { (it % 5).toDouble() }
    val c = DoubleArray(n * n)
    for (i in 0 until n) {
        for (k in 0 until n) {
            val x = a[i * n + k]
            for (j in 0 until n) {
                c[i * n + j] += x * b[k * n + j]
            }
        }
    }
    println(c.sum().toLong())
}
