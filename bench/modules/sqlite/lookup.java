// 100,000 lookups of a row by its key; prints the sum of the ages found.
import java.nio.file.Path;
import java.sql.DriverManager;

class Main {
    public static void main(String[] args) throws Exception {
        try (var db = DriverManager.getConnection("jdbc:sqlite:" + Path.of(args[0], "users.db"));
             var st = db.prepareStatement("select age from users where id = ?")) {
            long ages = 0;
            for (long i = 0; i < 100000; i++) {
                st.setLong(1, 1 + i * 7919 % 200000);
                try (var r = st.executeQuery()) {
                    r.next();
                    ages += r.getLong(1);
                }
            }
            System.out.println(ages);
        }
    }
}
