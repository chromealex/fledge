data class Person(val id: Int, val score: Int, val name: String)

fun check(people: List<Person>): Long = people.fold(0L) { h, p -> (h * 31 + p.id) % 1000000007 }

fun main() {
    val people = ArrayList<Person>()
    var x = 42L
    for (id in 0 until 1_000_000) {
        x = (x * 1103515245 + 12345) % 2147483648
        people.add(Person(id, (x / 1024 % 100000).toInt(), "user${x % 900000}"))
    }
    people.sortByDescending { it.score }
    println(check(people))
    people.sortBy { it.name }
    println(check(people))
}
