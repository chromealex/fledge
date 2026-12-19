// Counts IPv4 addresses with \b (java.util.regex).
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Pattern;

class Main {
    public static void main(String[] args) throws Exception {
        String text = Files.readString(Path.of(args[0], "log.txt"));
        Pattern re = Pattern.compile("\\b\\d{1,3}\\.\\d{1,3}\\.\\d{1,3}\\.\\d{1,3}\\b");
        System.out.println(re.matcher(text).results().count());
    }
}
