// HashMap<Int, Int>
fun main() {
    val c = HashMap<Int, Int>()
    var x = 1L
    repeat(5_000_000) {
        x = x * 48271 % 2147483647
        val k = (x % 100_000).toInt()
        c[k] = (c[k] ?: 0) + 1
    }
    val top = c.values.sortedDescending().take(5)
    println("${c.size} ${top.joinToString(" ")}")
}
