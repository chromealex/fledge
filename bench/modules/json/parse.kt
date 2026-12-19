// Parses 10 MB of JSON into a tree (Jackson); prints the number of users, the sum of their ages and the number of tags.
import com.fasterxml.jackson.databind.ObjectMapper
import java.io.File

fun main(args: Array<String>) {
    val users = ObjectMapper().readTree(File(args[0], "data.json").readBytes())
    val ages = users.sumOf { it["age"].asLong() }
    val tags = users.sumOf { it["tags"].size() }
    println("${users.size()} $ages $tags")
}
