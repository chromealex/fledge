class Tree(val left: Tree?, val right: Tree?)

fun build(depth: Int): Tree = if (depth == 0) Tree(null, null) else Tree(build(depth - 1), build(depth - 1))

fun size(t: Tree): Int = if (t.left == null) 1 else 1 + size(t.left) + size(t.right!!)

fun main() {
    val top = 16
    val longLived = build(top)
    for (depth in 4..top step 4) {
        val rounds = 1 shl (top - depth + 4)
        var total = 0
        repeat(rounds) { total += size(build(depth)) }
        println("$rounds trees of depth $depth: $total")
    }
    println(size(longLived))
}
