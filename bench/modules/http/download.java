// Downloads URL N times with java.net.http.HttpClient and prints the bytes. Usage: download URL N
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;

class Main {
    public static void main(String[] args) throws Exception {
        try (var client = HttpClient.newHttpClient()) {
            var request = HttpRequest.newBuilder(URI.create(args[0])).build();
            long total = 0;
            for (int i = 0; i < Integer.parseInt(args[1]); i++) {
                total += client.send(request, HttpResponse.BodyHandlers.ofByteArray()).body().length;
            }
            System.out.println(total);
        }
    }
}
