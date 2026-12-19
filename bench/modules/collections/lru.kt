// The usual JVM LRU: a LinkedHashMap in access order that drops its eldest entry
class Lru(private val cap: Int) : LinkedHashMap<Int, Int>(16, 0.75f, true) {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, Int>?) = size > cap
}

fun main() {
    val lru = Lru(50_000)
    var x = 1L
    var hits = 0
    for (i in 0 until 3_000_000) {
        x = x * 48271 % 2147483647
        val k = (x % 100_000).toInt()
        if (lru[k] != null) hits++ else lru[k] = i
    }
    println("${lru.size} $hits")
}
