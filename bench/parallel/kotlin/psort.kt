// psort: a[i] = fmix32(i) >> 1 filled in parallel, then a coroutine merge sort: THREADS blocks sorted with
// java.util.Arrays.sort, merged pairwise in parallel rounds.
import kotlinx.coroutines.*

fun fmix32(v: Int): Int {
    var x = v
    x = x xor (x ushr 16)
    x *= 0x85EBCA6B.toInt()
    x = x xor (x ushr 13)
    x *= 0xC2B2AE35.toInt()
    x = x xor (x ushr 16)
    return x
}

fun merge(src: IntArray, dst: IntArray, lo: Int, mid: Int, hi: Int) {
    var i = lo
    var j = mid
    for (k in lo until hi) dst[k] = if (j >= hi || (i < mid && src[i] <= src[j])) src[i++] else src[j++]
}

fun main(args: Array<String>) = runBlocking {
    val n = args[0].toInt()
    val t = System.getenv("THREADS")?.toInt() ?: 28
    val pool = Dispatchers.Default.limitedParallelism(t)
    var a = IntArray(n)
    var b = IntArray(n)
    var bounds = (0..t).map { (n.toLong() * it / t).toInt() }
    (0 until t).map { k ->
        launch(pool) {
            for (i in bounds[k] until bounds[k + 1]) a[i] = fmix32(i) ushr 1
            java.util.Arrays.sort(a, bounds[k], bounds[k + 1])
        }
    }.joinAll()
    while (bounds.size > 2) { // merge neighbouring runs until one is left
        val src = a
        val dst = b
        val runs = bounds.size - 1
        (0 until runs step 2).map { r ->
            launch(pool) {
                if (r + 1 < runs) merge(src, dst, bounds[r], bounds[r + 1], bounds[r + 2])
                else System.arraycopy(src, bounds[r], dst, bounds[r], bounds[r + 1] - bounds[r])
            }
        }.joinAll()
        bounds = bounds.filterIndexed { i, _ -> i % 2 == 0 || i == runs }
        a = dst
        b = src
    }
    val sum = a.sumOf { it.toLong() }
    println("$sum ${a[0]} ${a[n / 4]} ${a[n / 2]} ${a[3 * n / 4]} ${a[n - 1]}")
}
