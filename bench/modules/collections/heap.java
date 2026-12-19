// PriorityQueue<Integer> (a min-heap)
import java.util.PriorityQueue;

class Main {
    public static void main(String[] args) {
        var h = new PriorityQueue<Integer>();
        long x = 1, sum = 0;
        for (int i = 0; i < 2_000_000; i++) {
            x = x * 48271 % 2147483647;
            h.add((int) (x % 1_000_000_000));
            if (i % 2 == 1) sum += h.poll();
        }
        int prev = -1;
        boolean sorted = true;
        Integer v;
        while ((v = h.poll()) != null) {
            if (v < prev) sorted = false;
            prev = v;
            sum += v;
        }
        System.out.println(sum + " " + sorted);
    }
}
