// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
import java.nio.file.Files
import java.nio.file.Path
import java.sql.DriverManager

fun main(args: Array<String>) {
    val path = Path.of(args[0], "insert-kotlin.db")
    Files.deleteIfExists(path)
    DriverManager.getConnection("jdbc:sqlite:$path").use { db ->
        db.createStatement().use {
            it.execute("create table users(id integer primary key, name text not null, age int not null, score real not null)")
        }
        db.autoCommit = false
        db.prepareStatement("insert into users(name, age, score) values(?, ?, ?)").use { st ->
            for (i in 0L until 200000L) {
                st.setString(1, "user$i")
                st.setLong(2, 18 + i % 72)
                st.setDouble(3, (i % 10000) / 100.0)
                st.executeUpdate()
            }
        }
        db.commit()
        db.createStatement().use { st ->
            st.executeQuery("select count(*) from users").use { r ->
                r.next()
                println(r.getLong(1))
            }
        }
    }
}
