// psum: sum of the Collatz steps of 1..n with a parallel IntStream (common ForkJoin pool).
import java.util.stream.IntStream;

public class Psum {
    static long steps(long x) {
        long s = 0;
        while (x != 1) {
            x = x % 2 == 0 ? x / 2 : 3 * x + 1;
            s++;
        }
        return s;
    }

    public static void main(String[] args) {
        int n = Integer.parseInt(args[0]);
        System.out.println(IntStream.rangeClosed(1, n).parallel().mapToLong(Psum::steps).sum());
    }
}
