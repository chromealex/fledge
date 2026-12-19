// The benchmark server in Kotlin: the JDK's com.sun.net.httpserver with a virtual thread per request, Jackson for JSON.
// Usage: server PORT (threads: -XX:ActiveProcessorCount)
import com.fasterxml.jackson.databind.ObjectMapper
import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.util.concurrent.Executors

data class Item(val id: Long, val name: String, val price: Double, val tags: List<String>)

val json = ObjectMapper()

fun HttpExchange.send(type: String, body: ByteArray) {
    responseHeaders.set("Content-Type", type)
    sendResponseHeaders(200, body.size.toLong())
    responseBody.use { it.write(body) }
}

fun main(args: Array<String>) {
    val server = HttpServer.create(InetSocketAddress(args[0].toInt()), 1024)
    server.executor = Executors.newVirtualThreadPerTaskExecutor()
    server.createContext("/") { ex ->
        if (ex.requestURI.path == "/items") {
            val n = ex.requestURI.query?.removePrefix("n=")?.toIntOrNull() ?: 10
            val items = List(n) { Item(it.toLong(), "item $it", it * 1.5, listOf("a", "b")) }
            ex.send("application/json", json.writeValueAsBytes(items))
        } else {
            ex.send("text/plain", "Hello, World!".toByteArray())
        }
    }
    server.start()
}
