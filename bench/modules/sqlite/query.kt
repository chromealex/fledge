// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
import java.nio.file.Path
import java.sql.DriverManager

fun main(args: Array<String>) {
    DriverManager.getConnection("jdbc:sqlite:${Path.of(args[0], "users.db")}").use { db ->
        var ages = 0L
        var names = 0L
        var score = 0.0
        repeat(5) {
            db.prepareStatement("select id, name, age, score from users").use { st ->
                st.executeQuery().use { r ->
                    while (r.next()) {
                        names += r.getString(2).length
                        ages += r.getLong(3)
                        score += r.getDouble(4)
                    }
                }
            }
        }
        println("$ages\n$names\n${score.toLong()}")
    }
}
