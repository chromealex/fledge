// Masks e-mail addresses (kotlin.text.Regex).
import java.io.File

fun main(args: Array<String>) {
    val text = File(args[0], "log.txt").readText()
    println(Regex("""\w+@example\.com""").replace(text, "<email>").length)
}
