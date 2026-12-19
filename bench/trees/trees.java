class Main {
    record Tree(Tree left, Tree right) {}

    static Tree build(int depth) {
        return depth == 0 ? new Tree(null, null) : new Tree(build(depth - 1), build(depth - 1));
    }

    static int size(Tree t) {
        return t.left() == null ? 1 : 1 + size(t.left()) + size(t.right());
    }

    public static void main(String[] args) {
        int top = 16;
        Tree longLived = build(top);
        for (int depth = 4; depth <= top; depth += 4) {
            int rounds = 1 << (top - depth + 4);
            int total = 0;
            for (int r = 0; r < rounds; r++) {
                total += size(build(depth));
            }
            System.out.println(rounds + " trees of depth " + depth + ": " + total);
        }
        System.out.println(size(longLived));
    }
}
