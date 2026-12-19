// ptree: 10 times build a binary tree of depth n and count its nodes with ForkJoin RecursiveTasks,
// forking in the top levels (depth k < n - 8) and recursing plainly below.
import java.util.concurrent.RecursiveTask;

public class Ptree {
    static final int CUT = 8; // remaining depth at or below which we stop forking

    record Node(Node left, Node right) {}

    static Node build(int d) {
        return d == 0 ? new Node(null, null) : new Node(build(d - 1), build(d - 1));
    }

    static long count(Node n) {
        return n.left == null ? 1 : 1 + count(n.left) + count(n.right);
    }

    static class Build extends RecursiveTask<Node> {
        final int d;
        Build(int d) { this.d = d; }
        protected Node compute() {
            if (d <= CUT) return build(d);
            Build l = new Build(d - 1);
            l.fork();
            Node r = new Build(d - 1).compute();
            return new Node(l.join(), r);
        }
    }

    static class Count extends RecursiveTask<Long> {
        final Node n; final int d;
        Count(Node n, int d) { this.n = n; this.d = d; }
        protected Long compute() {
            if (d <= CUT) return count(n);
            Count l = new Count(n.left, d - 1);
            l.fork();
            long r = new Count(n.right, d - 1).compute();
            return 1 + l.join() + r;
        }
    }

    public static void main(String[] args) {
        int n = Integer.parseInt(args[0]);
        long total = 0;
        for (int r = 0; r < 10; r++) total += new Count(new Build(n).invoke(), n).invoke();
        System.out.println(total);
    }
}
