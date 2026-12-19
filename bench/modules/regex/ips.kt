// Counts IPv4 addresses with \b (kotlin.text.Regex).
import java.io.File

fun main(args: Array<String>) {
    val text = File(args[0], "log.txt").readText()
    println(Regex("""\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b""").findAll(text).count())
}
