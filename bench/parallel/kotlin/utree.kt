// utree: an irregular tree walked with coroutines, an async per child while depth k < n - 8, plain recursion below.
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

data class Result(val nodes: Long, val sum: Long) {
    operator fun plus(o: Result) = Result(nodes + o.nodes, sum + o.sum)
}

fun own(h: Int): Result {
    var w = h
    for (r in 0 until 100) w = fmix32(w + r)
    return Result(1, w.toUInt().toLong())
}

fun kids(h: Int) = (0 until h.toUInt().rem(5u).toInt()).map { h + it + 1 }

fun walk(id: Int, k: Int, n: Int): Result {
    val h = fmix32(id)
    var res = own(h)
    if (k < n) for (c in kids(h)) res += walk(c, k + 1, n)
    return res
}

suspend fun walkPar(id: Int, k: Int, n: Int): Result = if (k >= n - 8) walk(id, k, n) else coroutineScope {
    val h = fmix32(id)
    val parts = kids(h).map { async { walkPar(it, k + 1, n) } }
    parts.awaitAll().fold(own(h)) { a, b -> a + b }
}

fun main(args: Array<String>) {
    val n = args[0].toInt()
    val pool = Dispatchers.Default.limitedParallelism(System.getenv("THREADS")?.toInt() ?: 28)
    val r = runBlocking(pool) { walkPar(1, 0, n) }
    println("nodes ${r.nodes} sum ${r.sum}")
}
