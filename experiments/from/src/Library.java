// Library loans: books, members and loans with due dates; fines for late returns; reports per member.
import java.util.*;
import java.util.stream.*;

public class Library {
    static class LibraryException extends Exception {
        LibraryException(String msg) { super(msg); }
    }

    static class Book {
        final String isbn, title;
        final int copies;
        int out = 0;
        Book(String isbn, String title, int copies) { this.isbn = isbn; this.title = title; this.copies = copies; }
        boolean available() { return out < copies; }
    }

    static class Loan {
        final String member, isbn;
        final int day;
        Integer returned = null;
        Loan(String member, String isbn, int day) { this.member = member; this.isbn = isbn; this.day = day; }
        int fine() {
            if (returned == null) return 0;
            int late = returned - day - 14;
            return late > 0 ? late * 25 : 0;
        }
    }

    private final Map<String, Book> books = new LinkedHashMap<>();
    private final List<Loan> loans = new ArrayList<>();
    private final Set<String> members = new TreeSet<>();

    void addBook(String isbn, String title, int copies) { books.put(isbn, new Book(isbn, title, copies)); }

    void lend(String member, String isbn, int day) throws LibraryException {
        Book b = books.get(isbn);
        if (b == null) throw new LibraryException("no book " + isbn);
        if (!b.available()) throw new LibraryException("'" + b.title + "' is not available");
        long open = loans.stream().filter(l -> l.member.equals(member) && l.returned == null).count();
        if (open >= 2) throw new LibraryException(member + " already has " + open + " books");
        b.out++;
        members.add(member);
        loans.add(new Loan(member, isbn, day));
    }

    void giveBack(String member, String isbn, int day) throws LibraryException {
        Optional<Loan> loan = loans.stream()
            .filter(l -> l.member.equals(member) && l.isbn.equals(isbn) && l.returned == null)
            .findFirst();
        Loan l = loan.orElseThrow(() -> new LibraryException(member + " has no loan of " + isbn));
        l.returned = day;
        books.get(isbn).out--;
    }

    void report() {
        for (String m : members) {
            List<Loan> mine = loans.stream().filter(l -> l.member.equals(m)).collect(Collectors.toList());
            int fines = mine.stream().mapToInt(Loan::fine).sum();
            String titles = mine.stream().map(l -> books.get(l.isbn).title).sorted().collect(Collectors.joining(", "));
            System.out.printf("%s: %d loans, fines %d.%02d, %s%n", m, mine.size(), fines / 100, fines % 100, titles);
        }
        for (Book b : books.values()) {
            System.out.println(b.title + ": " + (b.copies - b.out) + "/" + b.copies + " on the shelf");
        }
        String popular = loans.stream()
            .collect(Collectors.groupingBy(l -> l.isbn, TreeMap::new, Collectors.counting()))
            .entrySet().stream().max(Map.Entry.comparingByValue())
            .map(e -> books.get(e.getKey()).title).orElse("none");
        System.out.println("most lent: " + popular);
    }

    public static void main(String[] args) {
        Library lib = new Library();
        lib.addBook("111", "Dune", 2);
        lib.addBook("222", "Emma", 1);
        lib.addBook("333", "Ulysses", 1);
        String[][] events = {
            {"lend", "kim", "111", "1"}, {"lend", "lee", "222", "2"}, {"lend", "kim", "222", "3"},
            {"lend", "kim", "333", "4"}, {"lend", "kim", "111", "5"}, {"return", "lee", "222", "30"},
            {"lend", "max", "222", "31"}, {"return", "kim", "111", "10"}, {"return", "max", "333", "32"},
            {"lend", "lee", "999", "33"}, {"lend", "max", "111", "34"}, {"return", "kim", "333", "40"},
        };
        int ok = 0;
        for (String[] e : events) {
            int day = Integer.parseInt(e[3]);
            try {
                if (e[0].equals("lend")) lib.lend(e[1], e[2], day); else lib.giveBack(e[1], e[2], day);
                ok++;
            } catch (LibraryException ex) {
                System.out.println("day " + day + ": " + ex.getMessage());
            }
        }
        System.out.println(ok + " of " + events.length + " events done");
        lib.report();
    }
}
