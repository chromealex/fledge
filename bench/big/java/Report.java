// Text output: result tables and the final region report.
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

final class Report {
    private Report() {}

    private static final int MAX_SHOWN = 20;

    private static String rtrim(String s) {
        int end = s.length();
        while (end > 0 && s.charAt(end - 1) == ' ') {
            end--;
        }
        return s.substring(0, end);
    }

    static String padRight(String s, int w) {
        return s + " ".repeat(w - s.length());
    }

    static String padLeft(String s, int w) {
        return " ".repeat(w - s.length()) + s;
    }

    // text of a cell of the result: column c of stored row r
    private static String cell(Result res, int c, int r) {
        return res.isText.get(c) ? res.texts.get(c).get(r) : Long.toString(res.ints.get(c).get(r));
    }

    // The lines printed for the result of a statement.
    static List<String> formatResult(Result res) {
        if (!res.err.isEmpty()) {
            return List.of("error: " + res.err);
        }
        if (!res.isTable) {
            return res.lines;
        }
        int n = res.order.size();
        int shown = Math.min(n, MAX_SHOWN);
        int nc = res.names.size();
        int[] widths = new int[nc];
        for (int c = 0; c < nc; c++) {
            int w = res.names.get(c).length();
            for (int i = 0; i < shown; i++) {
                w = Math.max(w, cell(res, c, res.order.get(i)).length());
            }
            widths[c] = w;
        }
        List<String> lines = new ArrayList<>();
        List<String> head = new ArrayList<>();
        List<String> rule = new ArrayList<>();
        for (int c = 0; c < nc; c++) {
            head.add(padRight(res.names.get(c), widths[c]));
            rule.add("-".repeat(widths[c]));
        }
        lines.add(rtrim(String.join(" | ", head)));
        lines.add(String.join("-+-", rule));
        for (int i = 0; i < shown; i++) {
            List<String> cells = new ArrayList<>();
            for (int c = 0; c < nc; c++) {
                String s = cell(res, c, res.order.get(i));
                cells.add(res.isText.get(c) ? padRight(s, widths[c]) : padLeft(s, widths[c]));
            }
            lines.add(rtrim(String.join(" | ", cells)));
        }
        if (n > MAX_SHOWN) {
            lines.add("...");
        }
        lines.add("(" + n + " rows)");
        return lines;
    }

    // cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
    static String dollars(long cents) {
        String sign = "";
        long v = cents;
        if (v < 0) {
            sign = "-";
            v = -v;
        }
        return String.format("%s%d.%02d", sign, v / 100, v % 100);
    }

    private static Table table(Db db, String name) {
        return db.tables.get(Tables.findTable(db, name));
    }

    // Customers and revenue per region, computed with the table functions directly.
    static List<String> regionReport(Db db) {
        String[] regions = {"north", "south", "east", "west", "center"};
        Table cities = table(db, "cities");
        Table customers = table(db, "customers");
        Table products = table(db, "products");
        Table orders = table(db, "orders");

        // city id -> region number
        Map<Long, Integer> cityRegion = new HashMap<>();
        int cId = Tables.colIndex(cities, "id");
        int cRegion = Tables.colIndex(cities, "region");
        for (int r : Tables.liveRows(cities)) {
            String name = Tables.getText(cities, r, cRegion);
            for (int i = 0; i < regions.length; i++) {
                if (regions[i].equals(name)) {
                    cityRegion.put(Tables.getInt(cities, r, cId), i);
                }
            }
        }

        // customer id -> region number, and customers per region
        Map<Long, Integer> custRegion = new HashMap<>();
        int[] counts = new int[regions.length];
        int kId = Tables.colIndex(customers, "id");
        int kCity = Tables.colIndex(customers, "city");
        for (int r : Tables.liveRows(customers)) {
            Integer reg = cityRegion.get(Tables.getInt(customers, r, kCity));
            if (reg != null) {
                custRegion.put(Tables.getInt(customers, r, kId), reg);
                counts[reg]++;
            }
        }

        // product id -> price
        Map<Long, Long> price = new HashMap<>();
        int pId = Tables.colIndex(products, "id");
        int pPrice = Tables.colIndex(products, "price");
        for (int r : Tables.liveRows(products)) {
            price.put(Tables.getInt(products, r, pId), Tables.getInt(products, r, pPrice));
        }

        long[] revenue = new long[regions.length];
        int oCust = Tables.colIndex(orders, "cust");
        int oProduct = Tables.colIndex(orders, "product");
        int oQty = Tables.colIndex(orders, "qty");
        int oStatus = Tables.colIndex(orders, "status");
        for (int r : Tables.liveRows(orders)) {
            if (Tables.getText(orders, r, oStatus).equals("returned")) {
                continue;
            }
            Integer reg = custRegion.get(Tables.getInt(orders, r, oCust));
            Long p = price.get(Tables.getInt(orders, r, oProduct));
            if (reg != null && p != null) {
                revenue[reg] += p * Tables.getInt(orders, r, oQty);
            }
        }

        List<String> lines = new ArrayList<>(List.of("== report"));
        for (int i = 0; i < regions.length; i++) {
            lines.add(regions[i] + ": customers=" + counts[i] + " revenue=" + dollars(revenue[i]));
        }
        return lines;
    }
}
