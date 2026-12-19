// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.

// ---- random numbers and words ----
class Rng {
    private var state = 12345L // the fixed start state of the benchmark
    private val syllables = "ka lo mi ra to ne su vi de po ri an el or us ix".split(' ')

    // next raw value, 0 .. 2^31-1
    fun next(): Long {
        state = (state * 1103515245 + 12345) % 2147483648
        return state
    }

    // a value in 0 .. n-1
    fun rand(n: Int) = (next() / 256 % n).toInt()

    // k random syllables, the first letter in upper case
    fun word(k: Int): String {
        val w = StringBuilder()
        repeat(k) {
            w.append(syllables[rand(16)])
        }
        w[0] = w[0].uppercaseChar()
        return w.toString()
    }

    // one item of a list of choices
    fun pick(choices: List<String>) = choices[rand(choices.size)]
}

// ---- generation ----
private const val N_CITIES = 40
private const val N_CUSTOMERS = 30000
private const val N_PRODUCTS = 3000
private const val N_ORDERS = 300000

class Dataset(val cities: String, val customers: String, val products: String, val orders: String)

private val REGIONS = listOf("north", "south", "east", "west", "center")
private val TIERS = listOf("bronze", "silver", "gold", "platinum")
private val CATEGORIES =
    listOf("books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office", "pets", "beauty")
private val STATUSES = listOf("new", "paid", "shipped", "returned")

private fun cities(r: Rng): String {
    val lines = mutableListOf("id:int,name:text,region:text,pop:int\n")
    for (i in 1..N_CITIES) {
        val k = 2 + r.rand(2)
        val name = r.word(k)
        val region = r.pick(REGIONS)
        val pop = 1000 + r.rand(900000)
        lines.add("$i,$name,$region,$pop\n")
    }
    return lines.joinToString("")
}

private fun customers(r: Rng): String {
    val lines = mutableListOf("id:int,name:text,city:int,age:int,tier:text\n")
    for (i in 1..N_CUSTOMERS) {
        val first = r.word(2)
        val last = r.word(3)
        val city = 1 + r.rand(N_CITIES)
        val age = 18 + r.rand(60)
        val t = r.pick(TIERS)
        lines.add("$i,$first $last,$city,$age,$t\n")
    }
    return lines.joinToString("")
}

private fun products(r: Rng): String {
    val lines = mutableListOf("id:int,name:text,category:text,price:int,stock:int\n")
    for (i in 1..N_PRODUCTS) {
        val name = r.word(3)
        val cat = r.pick(CATEGORIES)
        val price = 100 + r.rand(50000)
        val stock = r.rand(1000)
        lines.add("$i,$name,$cat,$price,$stock\n")
    }
    return lines.joinToString("")
}

private fun orders(r: Rng): String {
    val lines = mutableListOf("id:int,cust:int,product:int,qty:int,day:int,status:text\n")
    for (i in 1..N_ORDERS) {
        val cust = 1 + r.rand(N_CUSTOMERS)
        val product = 1 + r.rand(N_PRODUCTS)
        val qty = 1 + r.rand(10)
        val day = r.rand(365)
        val status = r.pick(STATUSES)
        lines.add("$i,$cust,$product,$qty,$day,$status\n")
    }
    return lines.joinToString("")
}

// all four CSV texts, generated in the fixed order cities, customers, products, orders
fun generate(): Dataset {
    val r = Rng()
    val cities = cities(r)
    val customers = customers(r)
    val products = products(r)
    val orders = orders(r)
    return Dataset(cities, customers, products, orders)
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

// parses a decimal integer with an optional leading minus sign
fun parseLong(s: String): Long {
    var neg = false
    var i = 0
    if (s.isNotEmpty() && s[0] == '-') {
        neg = true
        i = 1
    }
    var v = 0L
    while (i < s.length) {
        v = v * 10 + (s[i] - '0')
        i++
    }
    return if (neg) -v else v
}

// Creates a table from CSV text. Empty lines are skipped.
fun load(name: String, text: String): Table {
    val t = Table(name)
    val lines = text.split('\n')
    for (part in lines[0].split(',')) {
        val nt = part.split(':')
        addColumn(t, nt[0], nt[1] == "text")
    }
    val n = t.cols.size
    val ints = LongArray(n)
    val texts = Array(n) { "" }
    for (line in lines.subList(1, lines.size)) {
        if (line.isEmpty()) {
            continue
        }
        val fields = line.split(',')
        for (i in 0 until n) {
            if (t.cols[i].isText) {
                texts[i] = fields[i]
            } else {
                ints[i] = parseLong(fields[i])
            }
        }
        addRow(t, ints, texts)
    }
    return t
}
