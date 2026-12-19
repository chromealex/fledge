// The benchmark server in Java: the JDK's com.sun.net.httpserver with a virtual thread per request, Jackson for JSON.
// Usage: server PORT (threads: -XX:ActiveProcessorCount)
import com.fasterxml.jackson.databind.ObjectMapper;
import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.Executors;

class Main {
    record Item(long id, String name, double price, List<String> tags) {}

    static final ObjectMapper JSON = new ObjectMapper();

    static void send(HttpExchange ex, String type, byte[] body) throws IOException {
        ex.getResponseHeaders().set("Content-Type", type);
        ex.sendResponseHeaders(200, body.length);
        try (var out = ex.getResponseBody()) {
            out.write(body);
        }
    }

    public static void main(String[] args) throws IOException {
        var server = HttpServer.create(new InetSocketAddress(Integer.parseInt(args[0])), 1024);
        server.setExecutor(Executors.newVirtualThreadPerTaskExecutor());
        server.createContext("/", ex -> {
            if (ex.getRequestURI().getPath().equals("/items")) {
                int n = 10;
                String q = ex.getRequestURI().getQuery();
                if (q != null && q.startsWith("n=")) {
                    try {
                        n = Integer.parseInt(q.substring(2));
                    } catch (NumberFormatException e) {
                        n = 10;
                    }
                }
                var items = new Item[n];
                for (int i = 0; i < n; i++) {
                    items[i] = new Item(i, "item " + i, i * 1.5, List.of("a", "b"));
                }
                send(ex, "application/json", JSON.writeValueAsBytes(items));
            } else {
                send(ex, "text/plain", "Hello, World!".getBytes(StandardCharsets.UTF_8));
            }
        });
        server.start();
    }
}
