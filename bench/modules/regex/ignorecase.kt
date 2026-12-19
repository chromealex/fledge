// Counts (?i)timeout|refused (kotlin.text.Regex).
import java.io.File

fun main(args: Array<String>) {
    val text = File(args[0], "log.txt").readText()
    println(Regex("timeout|refused", RegexOption.IGNORE_CASE).findAll(text).count())
}
