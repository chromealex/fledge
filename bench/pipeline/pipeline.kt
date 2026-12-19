fun main() {
    val xs = IntArray(5_000_000) { (it.toLong() * 7919 % 1000003).toInt() }
    var total = 0L
    for (r in 1 until 21) {
        val low = r * 40000
        total += xs.asSequence().filter { it > low }.sumOf { (it * r % 1000).toLong() }
    }
    println(total)
}
