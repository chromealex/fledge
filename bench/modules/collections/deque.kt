// kotlin.collections.ArrayDeque<Int>
fun main() {
    val d = ArrayDeque<Int>()
    var sum = 0L
    for (i in 0 until 10_000_000) {
        d.addLast(i)
        if (i % 3 == 0) d.addFirst(i)
        if (i % 2 == 0) sum += d.removeFirstOrNull() ?: 0
        if (i % 5 == 0) sum += d.removeLastOrNull() ?: 0
    }
    println("${d.size} $sum")
}
