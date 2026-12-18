// HashSet<Int>
fun main() {
    val s = HashSet<Int>()
    var x = 1L
    repeat(2_000_000) {
        x = x * 48271 % 2147483647
        s.add((x % 1_000_000).toInt())
    }
    var hits = 0
    repeat(2_000_000) {
        x = x * 48271 % 2147483647
        if ((x % 1_000_000).toInt() in s) hits++
    }
    repeat(500_000) {
        x = x * 48271 % 2147483647
        s.remove((x % 1_000_000).toInt())
    }
    println("${s.size} $hits")
}
