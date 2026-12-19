// wcount: the file is cut into THREADS parts at whitespace; a parallel stream counts each part's words in its own
// HashMap, and the maps are merged at the end.
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.IntStream;

public class Wcount {
    static boolean space(byte c) {
        return c == ' ' || c == '\n' || c == '\t' || c == '\r' || c == 0x0b || c == '\f';
    }

    static Map<String, Integer> count(byte[] data, int from, int to) {
        Map<String, Integer> m = new HashMap<>();
        for (int i = from; i < to; ) {
            while (i < to && space(data[i])) i++;
            int j = i;
            while (j < to && !space(data[j])) j++;
            if (j > i) m.merge(new String(data, i, j - i, StandardCharsets.ISO_8859_1), 1, Integer::sum);
            i = j;
        }
        return m;
    }

    public static void main(String[] args) throws Exception {
        byte[] data = Files.readAllBytes(Path.of(args[0]));
        String ts = System.getenv("THREADS");
        int t = ts != null ? Integer.parseInt(ts) : 28;
        int[] cuts = new int[t + 1];
        cuts[t] = data.length;
        for (int k = 1; k < t; k++) {
            int c = Math.max((int) ((long) data.length * k / t), cuts[k - 1]);
            while (c < data.length && !space(data[c])) c++;
            cuts[k] = c;
        }
        List<Map<String, Integer>> maps = IntStream.range(0, t).parallel()
                .mapToObj(k -> count(data, cuts[k], cuts[k + 1])).toList();
        Map<String, Integer> all = new HashMap<>(maps.get(0));
        for (Map<String, Integer> m : maps.subList(1, t)) m.forEach((w, c) -> all.merge(w, c, Integer::sum));
        long total = 0;
        for (int c : all.values()) total += c;
        List<Map.Entry<String, Integer>> list = new ArrayList<>(all.entrySet());
        list.sort(Map.Entry.<String, Integer>comparingByValue().reversed().thenComparing(Map.Entry.comparingByKey()));
        StringBuilder sb = new StringBuilder("words " + total + " distinct " + all.size() + "\n");
        for (var e : list.subList(0, Math.min(10, list.size()))) sb.append(e.getKey()).append(' ').append(e.getValue()).append('\n');
        System.out.print(sb);
    }
}
