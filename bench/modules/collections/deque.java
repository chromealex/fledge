// ArrayDeque<Integer>
import java.util.ArrayDeque;

class Main {
    public static void main(String[] args) {
        var d = new ArrayDeque<Integer>();
        long sum = 0;
        for (int i = 0; i < 10_000_000; i++) {
            d.addLast(i);
            if (i % 3 == 0) d.addFirst(i);
            if (i % 2 == 0) {
                Integer v = d.pollFirst();
                sum += v == null ? 0 : v;
            }
            if (i % 5 == 0) {
                Integer v = d.pollLast();
                sum += v == null ? 0 : v;
            }
        }
        System.out.println(d.size() + " " + sum);
    }
}
