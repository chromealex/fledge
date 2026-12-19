// pipe: producer -> THREADS worker coroutines (mix) -> collector, over Channels of 1024.
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel

fun mix(x: UInt): UInt {
    var h = x
    repeat(100) { h = h * 1664525u + 1013904223u }
    return h
}

fun main(args: Array<String>) = runBlocking(Dispatchers.Default) { // producer and collector on Default, not on a blocked main thread
    val n = args[0].toInt()
    val t = System.getenv("THREADS")?.toInt() ?: 28
    val pool = Dispatchers.Default.limitedParallelism(t)
    val input = Channel<UInt>(1024)
    val output = Channel<UInt>(1024)
    launch { // producer
        for (i in 0 until n) input.send(i.toUInt())
        input.close()
    }
    repeat(t) { launch(pool) { for (x in input) output.send(mix(x)) } }
    var sum = 0L
    repeat(n) { sum += output.receive().toLong() }
    println(sum)
}
