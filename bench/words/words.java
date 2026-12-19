import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

class Main {
    static String word(int n) {
        StringBuilder s = new StringBuilder();
        do {
            s.append((char) ('a' + n % 26));
            n /= 26;
        } while (n != 0);
        return s.toString();
    }

    public static void main(String[] args) {
        List<String> words = new ArrayList<>();
        long x = 42;
        for (int i = 0; i < 3_000_000; i++) {
            x = (x * 1103515245 + 12345) % 2147483648L;
            words.add(word((int) ((x / 64 % 300) * (x / 65536 % 300))));
        }
        String text = String.join(" ", words);

        Map<String, Integer> counts = new HashMap<>();
        for (String w : text.split(" ")) {
            counts.merge(w, 1, Integer::sum);
        }
        List<Map.Entry<String, Integer>> top = new ArrayList<>(counts.entrySet());
        top.sort(Map.Entry.<String, Integer>comparingByValue().reversed().thenComparing(Map.Entry.comparingByKey()));
        System.out.println(top.size());
        for (var e : top.subList(0, 10)) {
            System.out.println(e.getKey() + " " + e.getValue());
        }
    }
}
