// psum: sum of the Collatz steps of 1..n, blocks of 4096 as coroutines (async/awaitAll) on THREADS threads.
import kotlinx.coroutines.*

fun steps(start: Long): Long {
    var x = start
    var s = 0L
    while (x != 1L) {
        x = if (x % 2 == 0L) x / 2 else 3 * x + 1
        s++
    }
    return s
}

fun blockSum(lo: Long, hi: Long): Long {
    var s = 0L
    for (i in lo..hi) s += steps(i)
    return s
}

fun main(args: Array<String>) = runBlocking {
    val n = args[0].toLong()
    val pool = Dispatchers.Default.limitedParallelism(System.getenv("THREADS")?.toInt() ?: 28)
    val block = 4096L
    val sums = (1..n step block).map { lo -> async(pool) { blockSum(lo, minOf(lo + block - 1, n)) } }.awaitAll()
    println(sums.sum())
}
