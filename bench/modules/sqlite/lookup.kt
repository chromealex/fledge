// 100,000 lookups of a row by its key; prints the sum of the ages found.
import java.nio.file.Path
import java.sql.DriverManager

fun main(args: Array<String>) {
    DriverManager.getConnection("jdbc:sqlite:${Path.of(args[0], "users.db")}").use { db ->
        db.prepareStatement("select age from users where id = ?").use { st ->
            var ages = 0L
            for (i in 0L until 100000L) {
                st.setLong(1, 1 + i * 7919 % 200000)
                st.executeQuery().use { r ->
                    r.next()
                    ages += r.getLong(1)
                }
            }
            println(ages)
        }
    }
}
