class Main {
    public static void main(String[] args) {
        int limit = 5_000_000, best = 0, bestN = 0;
        for (int i = 1; i < limit; i++) {
            long n = i;
            int steps = 0;
            while (n != 1) {
                n = (n & 1) == 0 ? n >> 1 : 3 * n + 1;
                steps++;
            }
            if (steps > best) {
                best = steps;
                bestN = i;
            }
        }
        System.out.println(bestN);
    }
}
