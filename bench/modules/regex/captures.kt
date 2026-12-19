// Sums a group over 5xx lines (kotlin.text.Regex).
import java.io.File

fun main(args: Array<String>) {
    val text = File(args[0], "log.txt").readText()
    var count = 0L
    var total = 0L
    for (m in Regex("""status=5\d\d took=(\d+)ms""").findAll(text)) {
        count++
        total += m.groupValues[1].toLong()
    }
    println("$count $total")
}
