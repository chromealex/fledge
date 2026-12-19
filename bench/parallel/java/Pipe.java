// pipe: producer -> THREADS worker virtual threads (mix) -> collector (main), over ArrayBlockingQueues of 1024.
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.BlockingQueue;

public class Pipe {
    static final Integer STOP = -1;

    static int mix(int x) {
        int h = x;
        for (int i = 0; i < 100; i++) h = h * 1664525 + 1013904223;
        return h;
    }

    static int threads() {
        String t = System.getenv("THREADS");
        return t != null ? Integer.parseInt(t) : 28;
    }

    public static void main(String[] args) throws InterruptedException {
        int n = Integer.parseInt(args[0]), t = threads();
        BlockingQueue<Integer> in = new ArrayBlockingQueue<>(1024), out = new ArrayBlockingQueue<>(1024);
        Thread.ofVirtual().start(() -> {
            try {
                for (int i = 0; i < n; i++) in.put(i);
                for (int k = 0; k < t; k++) in.put(STOP);
            } catch (InterruptedException e) { throw new RuntimeException(e); }
        });
        for (int k = 0; k < t; k++)
            Thread.ofVirtual().start(() -> {
                try {
                    for (Integer x; (x = in.take()) != STOP; ) out.put(mix(x));
                } catch (InterruptedException e) { throw new RuntimeException(e); }
            });
        long sum = 0;
        for (int i = 0; i < n; i++) sum += Integer.toUnsignedLong(out.take());
        System.out.println(sum);
    }
}
