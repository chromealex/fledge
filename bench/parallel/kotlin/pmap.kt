// pmap: out[i] = floor(sqrt(i)) filled and summed in THREADS blocks as coroutines (async/awaitAll).
import kotlinx.coroutines.*
import kotlin.math.sqrt

fun main(args: Array<String>) = runBlocking {
    val n = args[0].toInt()
    val t = System.getenv("THREADS")?.toInt() ?: 28
    val pool = Dispatchers.Default.limitedParallelism(t)
    val out = IntArray(n)
    val parts = (0 until t).map { k -> (n.toLong() * k / t).toInt() until (n.toLong() * (k + 1) / t).toInt() }
    parts.map { r -> launch(pool) { for (i in r) out[i] = sqrt(i.toDouble()).toInt() } }.joinAll()
    val sums = parts.map { r -> async(pool) { var s = 0L; for (i in r) s += out[i]; s } }.awaitAll()
    println(sums.sum())
}
