// java.util.PriorityQueue<Int> (Kotlin's library has no heap of its own)
import java.util.PriorityQueue

fun main() {
    val h = PriorityQueue<Int>()
    var x = 1L
    var sum = 0L
    for (i in 0 until 2_000_000) {
        x = x * 48271 % 2147483647
        h.add((x % 1_000_000_000).toInt())
        if (i % 2 == 1) sum += h.poll()
    }
    var prev = -1
    var sorted = true
    while (h.isNotEmpty()) {
        val v = h.poll()
        if (v < prev) sorted = false
        prev = v
        sum += v
    }
    println("$sum $sorted")
}
