// Reads 10 MB of JSON into data classes and writes them back as compact JSON (Jackson with its Kotlin module); prints its size in bytes.
import com.fasterxml.jackson.module.kotlin.jacksonObjectMapper
import com.fasterxml.jackson.module.kotlin.readValue
import java.io.File

data class Address(val city: String, val zip: String, val line: String)

data class User(
    val id: Long, val name: String, val email: String, val age: Int, val score: Double,
    val active: Boolean, val tags: List<String>, val address: Address, val note: String?,
)

fun main(args: Array<String>) {
    val mapper = jacksonObjectMapper()
    val users: List<User> = mapper.readValue(File(args[0], "data.json").readBytes())
    println(mapper.writeValueAsBytes(users).size)
}
