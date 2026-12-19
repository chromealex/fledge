// The usual Java LRU: a LinkedHashMap in access order that drops its eldest entry
import java.util.LinkedHashMap;
import java.util.Map;

class Main {
    public static void main(String[] args) {
        final int cap = 50_000;
        var lru = new LinkedHashMap<Integer, Integer>(16, 0.75f, true) {
            @Override
            protected boolean removeEldestEntry(Map.Entry<Integer, Integer> eldest) {
                return size() > cap;
            }
        };
        long x = 1;
        int hits = 0;
        for (int i = 0; i < 3_000_000; i++) {
            x = x * 48271 % 2147483647;
            int k = (int) (x % 100_000);
            if (lru.get(k) != null) hits++;
            else lru.put(k, i);
        }
        System.out.println(lru.size() + " " + hits);
    }
}
