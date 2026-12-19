import java.util.ArrayList;
import java.util.List;

class Main {
    public static void main(String[] args) {
        StringBuilder csv = new StringBuilder();
        long x = 42;
        for (int i = 0; i < 1_000_000; i++) {
            x = (x * 1103515245 + 12345) % 2147483648L;
            csv.append(i).append(",item").append(x % 5000).append(',').append(x / 5000 % 1000).append('\n');
        }
        String text = csv.toString();
        System.out.println(text.length());

        int total = 0;
        List<String> out = new ArrayList<>();
        for (String line : text.strip().split("\n")) {
            String[] cells = line.split(",");
            int price = Integer.parseInt(cells[2]);
            if (price >= 100) {
                total += price;
                out.add(cells[1].toUpperCase() + "=" + cells[2]);
            }
        }
        String result = String.join(";", out);
        System.out.println(total);
        System.out.println(result.length());
        System.out.println(result.substring(0, 60));
    }
}
