// wcount: the file is cut into THREADS parts at whitespace; a coroutine per part counts its words in its own
// HashMap, and the maps are merged at the end.
import kotlinx.coroutines.*
import java.io.File

fun space(c: Byte) = c == ' '.code.toByte() || c in 9..13

fun count(data: ByteArray, from: Int, to: Int): HashMap<String, Int> {
    val m = HashMap<String, Int>()
    var i = from
    while (i < to) {
        while (i < to && space(data[i])) i++
        var j = i
        while (j < to && !space(data[j])) j++
        if (j > i) m.merge(String(data, i, j - i, Charsets.ISO_8859_1), 1, Int::plus)
        i = j
    }
    return m
}

fun main(args: Array<String>) = runBlocking {
    val data = File(args[0]).readBytes()
    val t = System.getenv("THREADS")?.toInt() ?: 28
    val pool = Dispatchers.Default.limitedParallelism(t)
    val cuts = IntArray(t + 1)
    cuts[t] = data.size
    for (k in 1 until t) {
        var c = maxOf((data.size.toLong() * k / t).toInt(), cuts[k - 1])
        while (c < data.size && !space(data[c])) c++
        cuts[k] = c
    }
    val maps = (0 until t).map { k -> async(pool) { count(data, cuts[k], cuts[k + 1]) } }.awaitAll()
    val all = maps[0]
    for (m in maps.drop(1)) for ((w, c) in m) all.merge(w, c, Int::plus)
    val top = all.entries.sortedWith(compareBy<Map.Entry<String, Int>>({ -it.value }, { it.key })).take(10)
    println("words ${all.values.sumOf { it.toLong() }} distinct ${all.size}")
    for ((w, c) in top) println("$w $c")
}
