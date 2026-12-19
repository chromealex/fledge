// Parses 10 MB of JSON into a tree (Jackson); prints the number of users, the sum of their ages and the number of tags.
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.file.Files;
import java.nio.file.Path;

class Main {
    public static void main(String[] args) throws Exception {
        byte[] bytes = Files.readAllBytes(Path.of(args[0], "data.json"));
        JsonNode users = new ObjectMapper().readTree(bytes);
        long ages = 0;
        int tags = 0;
        for (JsonNode u : users) {
            ages += u.get("age").asLong();
            tags += u.get("tags").size();
        }
        System.out.println(users.size() + " " + ages + " " + tags);
    }
}
