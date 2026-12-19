// Reads 10 MB of JSON straight into data classes (Jackson with its Kotlin module); prints the number of users, the sum of their ages and the number of tags.
import com.fasterxml.jackson.module.kotlin.jacksonObjectMapper
import com.fasterxml.jackson.module.kotlin.readValue
import java.io.File

data class Address(val city: String, val zip: String, val line: String)

data class User(
    val id: Long, val name: String, val email: String, val age: Int, val score: Double,
    val active: Boolean, val tags: List<String>, val address: Address, val note: String?,
)

fun main(args: Array<String>) {
    val users: List<User> = jacksonObjectMapper().readValue(File(args[0], "data.json").readBytes())
    println("${users.size} ${users.sumOf { it.age.toLong() }} ${users.sumOf { it.tags.size }}")
}
