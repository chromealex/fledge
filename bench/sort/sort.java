import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;

class Main {
    record Person(int id, int score, String name) {}

    static long check(List<Person> people) {
        long h = 0;
        for (Person p : people) {
            h = (h * 31 + p.id()) % 1000000007;
        }
        return h;
    }

    public static void main(String[] args) {
        List<Person> people = new ArrayList<>();
        long x = 42;
        for (int id = 0; id < 1_000_000; id++) {
            x = (x * 1103515245 + 12345) % 2147483648L;
            people.add(new Person(id, (int) (x / 1024 % 100000), "user" + x % 900000));
        }
        people.sort(Comparator.comparingInt(Person::score).reversed());
        System.out.println(check(people));
        people.sort(Comparator.comparing(Person::name));
        System.out.println(check(people));
    }
}
