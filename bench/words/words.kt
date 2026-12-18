fun word(start: Int): String {
    var n = start
    val s = StringBuilder()
    do {
        s.append('a' + n % 26)
        n /= 26
    } while (n != 0)
    return s.toString()
}

fun main() {
    val words = ArrayList<String>()
    var x = 42L
    repeat(3_000_000) {
        x = (x * 1103515245 + 12345) % 2147483648
        words.add(word(((x / 64 % 300) * (x / 65536 % 300)).toInt()))
    }
    val text = words.joinToString(" ")

    val counts = HashMap<String, Int>()
    for (w in text.split(' ')) {
        counts[w] = (counts[w] ?: 0) + 1
    }
    val top = counts.entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key })
    println(top.size)
    for ((w, n) in top.take(10)) {
        println("$w $n")
    }
}
