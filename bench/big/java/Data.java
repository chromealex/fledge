// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

// ---- random numbers and words ----
final class Rng {
    private long state = 12345; // the fixed start state of the benchmark
    private final String[] syllables = "ka lo mi ra to ne su vi de po ri an el or us ix".split(" ");

    // next raw value, 0 .. 2^31-1
    long next() {
        state = (state * 1103515245 + 12345) % 2147483648L;
        return state;
    }

    // a value in 0 .. n-1
    int rand(int n) {
        return (int) (next() / 256 % n);
    }

    // k random syllables, the first letter in upper case
    String word(int k) {
        StringBuilder w = new StringBuilder();
        for (int i = 0; i < k; i++) {
            w.append(syllables[rand(16)]);
        }
        w.setCharAt(0, Character.toUpperCase(w.charAt(0)));
        return w.toString();
    }

    // one item of a list of choices
    String pick(String[] choices) {
        return choices[rand(choices.length)];
    }
}

record Dataset(String cities, String customers, String products, String orders) {}

final class Data {
    private Data() {}

    private static final int N_CITIES = 40;
    private static final int N_CUSTOMERS = 30000;
    private static final int N_PRODUCTS = 3000;
    private static final int N_ORDERS = 300000;

    private static final String[] REGIONS = {"north", "south", "east", "west", "center"};
    private static final String[] TIERS = {"bronze", "silver", "gold", "platinum"};
    private static final String[] CATEGORIES =
        {"books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office", "pets", "beauty"};
    private static final String[] STATUSES = {"new", "paid", "shipped", "returned"};

    private static String cities(Rng r) {
        List<String> lines = new ArrayList<>(List.of("id:int,name:text,region:text,pop:int\n"));
        for (int i = 1; i < N_CITIES + 1; i++) {
            int k = 2 + r.rand(2);
            String name = r.word(k);
            String region = r.pick(REGIONS);
            int pop = 1000 + r.rand(900000);
            lines.add(i + "," + name + "," + region + "," + pop + "\n");
        }
        return String.join("", lines);
    }

    private static String customers(Rng r) {
        List<String> lines = new ArrayList<>(List.of("id:int,name:text,city:int,age:int,tier:text\n"));
        for (int i = 1; i < N_CUSTOMERS + 1; i++) {
            String first = r.word(2);
            String last = r.word(3);
            int city = 1 + r.rand(N_CITIES);
            int age = 18 + r.rand(60);
            String t = r.pick(TIERS);
            lines.add(i + "," + first + " " + last + "," + city + "," + age + "," + t + "\n");
        }
        return String.join("", lines);
    }

    private static String products(Rng r) {
        List<String> lines = new ArrayList<>(List.of("id:int,name:text,category:text,price:int,stock:int\n"));
        for (int i = 1; i < N_PRODUCTS + 1; i++) {
            String name = r.word(3);
            String cat = r.pick(CATEGORIES);
            int price = 100 + r.rand(50000);
            int stock = r.rand(1000);
            lines.add(i + "," + name + "," + cat + "," + price + "," + stock + "\n");
        }
        return String.join("", lines);
    }

    private static String orders(Rng r) {
        List<String> lines = new ArrayList<>(List.of("id:int,cust:int,product:int,qty:int,day:int,status:text\n"));
        for (int i = 1; i < N_ORDERS + 1; i++) {
            int cust = 1 + r.rand(N_CUSTOMERS);
            int product = 1 + r.rand(N_PRODUCTS);
            int qty = 1 + r.rand(10);
            int day = r.rand(365);
            String status = r.pick(STATUSES);
            lines.add(i + "," + cust + "," + product + "," + qty + "," + day + "," + status + "\n");
        }
        return String.join("", lines);
    }

    // all four CSV texts, generated in the fixed order cities, customers, products, orders
    static Dataset generate() {
        Rng r = new Rng();
        String cities = cities(r);
        String customers = customers(r);
        String products = products(r);
        String orders = orders(r);
        return new Dataset(cities, customers, products, orders);
    }

    // ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

    // parses a decimal integer with an optional leading minus sign
    static long parseLong(String s) {
        boolean neg = false;
        int i = 0;
        if (!s.isEmpty() && s.charAt(0) == '-') {
            neg = true;
            i = 1;
        }
        long v = 0;
        for (; i < s.length(); i++) {
            v = v * 10 + (s.charAt(i) - '0');
        }
        return neg ? -v : v;
    }

    // Creates a table from CSV text. Empty lines are skipped.
    static Table load(String name, String text) {
        Table t = new Table(name);
        String[] lines = text.split("\n", -1);
        for (String part : lines[0].split(",", -1)) {
            String[] nt = part.split(":", -1);
            Tables.addColumn(t, nt[0], nt[1].equals("text"));
        }
        int n = t.cols.size();
        long[] ints = new long[n];
        String[] texts = new String[n];
        Arrays.fill(texts, "");
        for (int l = 1; l < lines.length; l++) {
            String line = lines[l];
            if (line.isEmpty()) {
                continue;
            }
            String[] fields = line.split(",", -1);
            for (int i = 0; i < n; i++) {
                if (t.cols.get(i).isText) {
                    texts[i] = fields[i];
                } else {
                    ints[i] = parseLong(fields[i]);
                }
            }
            Tables.addRow(t, ints, texts);
        }
        return t;
    }
}
