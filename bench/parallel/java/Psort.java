// psort: a[i] = fmix32(i) >> 1 filled with Arrays.parallelSetAll and sorted with Arrays.parallelSort.
import java.util.Arrays;

public class Psort {
    static int fmix32(int x) {
        x ^= x >>> 16;
        x *= 0x85EBCA6B;
        x ^= x >>> 13;
        x *= 0xC2B2AE35;
        x ^= x >>> 16;
        return x;
    }

    public static void main(String[] args) {
        int n = Integer.parseInt(args[0]);
        int[] a = new int[n];
        Arrays.parallelSetAll(a, i -> fmix32(i) >>> 1);
        Arrays.parallelSort(a);
        long sum = Arrays.stream(a).parallel().asLongStream().sum();
        System.out.println(sum + " " + a[0] + " " + a[n / 4] + " " + a[n / 2] + " " + a[3 * n / 4] + " " + a[n - 1]);
    }
}
