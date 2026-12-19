// Reads all 200,000 rows of a table five times; prints the sums of ages, of name lengths and of scores.
import java.nio.file.Path;
import java.sql.DriverManager;

class Main {
    public static void main(String[] args) throws Exception {
        try (var db = DriverManager.getConnection("jdbc:sqlite:" + Path.of(args[0], "users.db"))) {
            long ages = 0, names = 0;
            double score = 0;
            for (int round = 0; round < 5; round++) {
                try (var st = db.prepareStatement("select id, name, age, score from users"); var r = st.executeQuery()) {
                    while (r.next()) {
                        names += r.getString(2).length();
                        ages += r.getLong(3);
                        score += r.getDouble(4);
                    }
                }
            }
            System.out.println(ages + "\n" + names + "\n" + (long) score);
        }
    }
}
