fun main() {
    val limit = 5_000_000
    var best = 0
    var bestN = 0
    for (i in 1 until limit) {
        var n = i.toLong()
        var steps = 0
        while (n != 1L) {
            n = if (n and 1L == 0L) n shr 1 else 3 * n + 1
            steps++
        }
        if (steps > best) {
            best = steps
            bestN = i
        }
    }
    println(bestN)
}
