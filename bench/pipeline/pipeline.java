import java.util.stream.IntStream;

class Main {
    public static void main(String[] args) {
        int[] xs = IntStream.range(0, 5_000_000).map(i -> (int) ((long) i * 7919 % 1000003)).toArray();
        long total = 0;
        for (int r = 1; r < 21; r++) {
            int low = r * 40000, k = r;
            total += IntStream.of(xs).filter(x -> x > low).mapToLong(x -> x * k % 1000).sum();
        }
        System.out.println(total);
    }
}
