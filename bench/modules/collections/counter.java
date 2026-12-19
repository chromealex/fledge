// HashMap<Integer, Integer>
import java.util.Arrays;
import java.util.HashMap;

class Main {
    public static void main(String[] args) {
        var c = new HashMap<Integer, Integer>();
        long x = 1;
        for (int i = 0; i < 5_000_000; i++) {
            x = x * 48271 % 2147483647;
            c.merge((int) (x % 100_000), 1, Integer::sum);
        }
        int[] counts = c.values().stream().mapToInt(Integer::intValue).toArray();
        Arrays.sort(counts);
        var out = new StringBuilder().append(c.size());
        for (int i = 0; i < 5; i++) out.append(' ').append(counts[counts.length - 1 - i]);
        System.out.println(out);
    }
}
