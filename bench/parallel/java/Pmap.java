// pmap: out[i] = floor(sqrt(i)) filled with Arrays.parallelSetAll, then summed with a parallel stream.
import java.util.Arrays;

public class Pmap {
    public static void main(String[] args) {
        int n = Integer.parseInt(args[0]);
        int[] out = new int[n];
        Arrays.parallelSetAll(out, i -> (int) Math.sqrt(i));
        System.out.println(Arrays.stream(out).parallel().asLongStream().sum());
    }
}
