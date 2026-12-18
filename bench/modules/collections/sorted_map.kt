// java.util.TreeMap<Int, Int> (Kotlin's library has no sorted map of its own)
import java.util.TreeMap

fun main() {
    val m = TreeMap<Int, Int>()
    var x = 1L
    for (i in 0 until 500_000) {
        x = x * 48271 % 2147483647
        m[(x % 2_000_000).toInt()] = i
    }
    var found = 0
    var sum = 0L
    repeat(500_000) {
        x = x * 48271 % 2147483647
        m[(x % 2_000_000).toInt()]?.let {
            found++
            sum += it
        }
    }
    repeat(100_000) {
        x = x * 48271 % 2147483647
        m.remove((x % 2_000_000).toInt())
    }
    var inside = 0L
    repeat(10_000) {
        x = x * 48271 % 2147483647
        val lo = (x % 2_000_000).toInt()
        inside += m.subMap(lo, lo + 1000).size
    }
    var check = 0L
    var n = 0L
    for (k in m.keys) {
        n++
        check += k * (n % 7)
    }
    println("${m.size} $found $sum $inside $check")
}
