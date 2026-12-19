// Downloads URL N times with java.net.http.HttpClient and prints the bytes. Usage: download URL N
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse

fun main(args: Array<String>) {
    HttpClient.newHttpClient().use { client ->
        val request = HttpRequest.newBuilder(URI.create(args[0])).build()
        var total = 0L
        repeat(args[1].toInt()) {
            total += client.send(request, HttpResponse.BodyHandlers.ofByteArray()).body().size
        }
        println(total)
    }
}
