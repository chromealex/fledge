// TreeMap<Integer, Integer>
import java.util.TreeMap;

class Main {
    public static void main(String[] args) {
        var m = new TreeMap<Integer, Integer>();
        long x = 1;
        for (int i = 0; i < 500_000; i++) {
            x = x * 48271 % 2147483647;
            m.put((int) (x % 2_000_000), i);
        }
        long found = 0, sum = 0;
        for (int i = 0; i < 500_000; i++) {
            x = x * 48271 % 2147483647;
            Integer v = m.get((int) (x % 2_000_000));
            if (v != null) {
                found++;
                sum += v;
            }
        }
        for (int i = 0; i < 100_000; i++) {
            x = x * 48271 % 2147483647;
            m.remove((int) (x % 2_000_000));
        }
        long inside = 0;
        for (int i = 0; i < 10_000; i++) {
            x = x * 48271 % 2147483647;
            int lo = (int) (x % 2_000_000);
            inside += m.subMap(lo, lo + 1000).size();
        }
        long check = 0, n = 0;
        for (int k : m.keySet()) {
            n++;
            check += k * (n % 7);
        }
        System.out.println(m.size() + " " + found + " " + sum + " " + inside + " " + check);
    }
}
