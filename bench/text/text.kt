fun main() {
    val csv = StringBuilder()
    var x = 42L
    for (i in 0 until 1_000_000) {
        x = (x * 1103515245 + 12345) % 2147483648
        csv.append("$i,item${x % 5000},${x / 5000 % 1000}\n")
    }
    val text = csv.toString()
    println(text.length)

    var total = 0
    val out = ArrayList<String>()
    for (line in text.trim().split('\n')) {
        val cells = line.split(',')
        val price = cells[2].toInt()
        if (price >= 100) {
            total += price
            out.add(cells[1].uppercase() + "=" + cells[2])
        }
    }
    val result = out.joinToString(";")
    println(total)
    println(result.length)
    println(result.substring(0, 60))
}
