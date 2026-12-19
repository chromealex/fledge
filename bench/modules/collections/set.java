// HashSet<Integer>
import java.util.HashSet;

class Main {
    public static void main(String[] args) {
        var s = new HashSet<Integer>();
        long x = 1;
        for (int i = 0; i < 2_000_000; i++) {
            x = x * 48271 % 2147483647;
            s.add((int) (x % 1_000_000));
        }
        int hits = 0;
        for (int i = 0; i < 2_000_000; i++) {
            x = x * 48271 % 2147483647;
            if (s.contains((int) (x % 1_000_000))) hits++;
        }
        for (int i = 0; i < 500_000; i++) {
            x = x * 48271 % 2147483647;
            s.remove((int) (x % 1_000_000));
        }
        System.out.println(s.size() + " " + hits);
    }
}
