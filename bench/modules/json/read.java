// Reads 10 MB of JSON straight into records (Jackson); prints the number of users, the sum of their ages and the number of tags.
import com.fasterxml.jackson.core.type.TypeReference;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

class Main {
    record Address(String city, String zip, String line) {}

    record User(long id, String name, String email, int age, double score, boolean active, List<String> tags, Address address, String note) {}

    public static void main(String[] args) throws Exception {
        byte[] bytes = Files.readAllBytes(Path.of(args[0], "data.json"));
        List<User> users = new ObjectMapper().readValue(bytes, new TypeReference<List<User>>() {});
        long ages = users.stream().mapToLong(User::age).sum();
        int tags = users.stream().mapToInt(u -> u.tags().size()).sum();
        System.out.println(users.size() + " " + ages + " " + tags);
    }
}
