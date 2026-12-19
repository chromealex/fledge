// Sums a group over 5xx lines (java.util.regex).
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

class Main {
    public static void main(String[] args) throws Exception {
        String text = Files.readString(Path.of(args[0], "log.txt"));
        Matcher m = Pattern.compile("status=5\\d\\d took=(\\d+)ms").matcher(text);
        long count = 0, total = 0;
        while (m.find()) {
            count++;
            total += Long.parseLong(m.group(1));
        }
        System.out.println(count + " " + total);
    }
}
