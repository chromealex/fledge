// utree: an irregular tree walked with ForkJoin RecursiveTasks, a task per child while depth k < n - 8,
// plain recursion below.
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.RecursiveTask;

public class Utree {
    static int fmix32(int x) {
        x ^= x >>> 16;
        x *= 0x85EBCA6B;
        x ^= x >>> 13;
        x *= 0xC2B2AE35;
        x ^= x >>> 16;
        return x;
    }

    static int n;

    record Result(long nodes, long sum) {
        Result plus(Result o) { return new Result(nodes + o.nodes, sum + o.sum); }
    }

    static Result own(int h) {
        int w = h;
        for (int r = 0; r < 100; r++) w = fmix32(w + r);
        return new Result(1, Integer.toUnsignedLong(w));
    }

    static Result walk(int id, int k) {
        int h = fmix32(id);
        Result res = own(h);
        if (k < n)
            for (int c = 0; c < Integer.remainderUnsigned(h, 5); c++) res = res.plus(walk(h + c + 1, k + 1));
        return res;
    }

    static class Walk extends RecursiveTask<Result> {
        final int id, k;
        Walk(int id, int k) { this.id = id; this.k = k; }
        protected Result compute() {
            if (k >= n - 8) return walk(id, k);
            int h = fmix32(id);
            List<Walk> kids = new ArrayList<>();
            for (int c = 0; c < Integer.remainderUnsigned(h, 5); c++) kids.add(new Walk(h + c + 1, k + 1));
            invokeAll(kids);
            Result res = own(h);
            for (Walk w : kids) res = res.plus(w.join());
            return res;
        }
    }

    public static void main(String[] args) {
        n = Integer.parseInt(args[0]);
        Result r = new Walk(1, 0).invoke();
        System.out.println("nodes " + r.nodes + " sum " + r.sum);
    }
}
