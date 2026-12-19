// Masks e-mail addresses (java.util.regex).
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Pattern;

class Main {
    public static void main(String[] args) throws Exception {
        String text = Files.readString(Path.of(args[0], "log.txt"));
        System.out.println(Pattern.compile("\\w+@example\\.com").matcher(text).replaceAll("<email>").length());
    }
}
