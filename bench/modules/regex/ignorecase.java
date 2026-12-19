// Counts (?i)timeout|refused (java.util.regex).
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Pattern;

class Main {
    public static void main(String[] args) throws Exception {
        String text = Files.readString(Path.of(args[0], "log.txt"));
        System.out.println(Pattern.compile("(?i)timeout|refused").matcher(text).results().count());
    }
}
