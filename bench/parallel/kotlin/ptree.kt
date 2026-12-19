// ptree: 10 times build a binary tree of depth n and count its nodes with coroutines (async for the left
// subtree) in the top levels (depth k < n - 8), plain recursion below.
import kotlinx.coroutines.*

class Node(val left: Node?, val right: Node?)

const val CUT = 8 // remaining depth at or below which we stop forking

fun build(d: Int): Node = if (d == 0) Node(null, null) else Node(build(d - 1), build(d - 1))

fun count(n: Node): Long = if (n.left == null) 1 else 1 + count(n.left) + count(n.right!!)

suspend fun buildPar(d: Int): Node = if (d <= CUT) build(d) else coroutineScope {
    val l = async { buildPar(d - 1) }
    val r = buildPar(d - 1)
    Node(l.await(), r)
}

suspend fun countPar(n: Node, d: Int): Long = if (d <= CUT) count(n) else coroutineScope {
    val l = async { countPar(n.left!!, d - 1) }
    1 + countPar(n.right!!, d - 1) + l.await()
}

fun main(args: Array<String>) {
    val n = args[0].toInt()
    val pool = Dispatchers.Default.limitedParallelism(System.getenv("THREADS")?.toInt() ?: 28)
    val total = runBlocking(pool) { (0 until 10).sumOf { countPar(buildPar(n), n) } }
    println(total)
}
