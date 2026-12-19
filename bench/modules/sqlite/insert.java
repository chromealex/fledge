// 200,000 inserts with parameters in one transaction into a new database file; prints the count.
import java.nio.file.Files;
import java.nio.file.Path;
import java.sql.DriverManager;

class Main {
    public static void main(String[] args) throws Exception {
        Path path = Path.of(args[0], "insert-java.db");
        Files.deleteIfExists(path);
        try (var db = DriverManager.getConnection("jdbc:sqlite:" + path)) {
            try (var st = db.createStatement()) {
                st.execute("create table users(id integer primary key, name text not null, age int not null, score real not null)");
            }
            db.setAutoCommit(false);
            try (var st = db.prepareStatement("insert into users(name, age, score) values(?, ?, ?)")) {
                for (long i = 0; i < 200000; i++) {
                    st.setString(1, "user" + i);
                    st.setLong(2, 18 + i % 72);
                    st.setDouble(3, (i % 10000) / 100.0);
                    st.executeUpdate();
                }
            }
            db.commit();
            try (var st = db.createStatement(); var r = st.executeQuery("select count(*) from users")) {
                r.next();
                System.out.println(r.getLong(1));
            }
        }
    }
}
