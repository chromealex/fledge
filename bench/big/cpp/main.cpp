// minidb: a small in-memory database, the "big program" benchmark.
// Generates four tables as CSV text, loads them, runs a fixed script of statements,
// two loops of generated queries with checksums, and a report made with the table functions.
// (A port of bench/big/fdg/main.fdg; see there for the choices where the specification is silent.)
#include <cstdint>
#include <iostream>
#include <string>
#include <vector>

#include "data.hpp"
#include "exec.hpp"
#include "report.hpp"
#include "table.hpp"

namespace {

constexpr std::int64_t MOD = 1000000007;

std::vector<std::string> script() {
    return {
        "SELECT * FROM cities LIMIT 5",
        "select id, name, region, pop from cities where region = 'north' order by pop desc",
        "SELECT id, name, age, tier FROM customers WHERE city = 7 AND age >= 69 ORDER BY age DESC, name",
        "EXPLAIN SELECT id FROM customers WHERE age > 30 AND city = 7",
        "EXPLAIN SELECT id FROM customers WHERE city = 7 OR age > 30",
        "SELECT name, category, price FROM products WHERE (category = 'books' OR category = 'music') AND NOT price < 45000 ORDER BY price DESC LIMIT 8",
        "SELECT id, name, city FROM customers WHERE name CONTAINS 'elo' AND (age < 25 OR age > 72) AND city < 6 ORDER BY id LIMIT 10",
        "Select id, name, tier From customers Where name STARTS 'Ka' And tier != 'gold' And age >= 75 And city > 30 Order By name, id DESC",
        "Select category, COUNT(*) AS n, SUM(stock), MAX(price) - MIN(price) AS spread FROM products GROUP BY category ORDER BY n DESC, category",
        "SELECT status, COUNT(*), SUM(qty), SUM(qty) * 2 AS double_qty, AVG(qty * 100) FROM orders GROUP BY status ORDER BY 1",
        "SELECT customers.age, cities.region, COUNT(*) AS n, SUM(orders.qty * products.price) / 100 AS dollars FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id JOIN products ON orders.product = products.id GROUP BY customers.age, cities.region ORDER BY dollars DESC LIMIT 25",
        "SELECT id, price, stock, price * stock AS value, price / 100 AS dollars, price % 100 AS cents, stock / 0, stock % 0, -price + 1 FROM products WHERE id <= 5",
        "SELECT orders.id, customers.name, orders.qty, orders.day FROM orders JOIN customers ON orders.cust = customers.id WHERE orders.cust = 4242 ORDER BY orders.day DESC",
        "SELECT cities.region, COUNT(*), SUM(orders.qty) AS items FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id GROUP BY cities.region ORDER BY 3 DESC",
        "EXPLAIN SELECT cities.region, COUNT(*), SUM(orders.qty) AS items FROM orders JOIN customers ON orders.cust = customers.id JOIN cities ON customers.city = cities.id GROUP BY cities.region ORDER BY 3 DESC",
        "SELECT products.category, SUM(products.price * orders.qty) AS revenue, COUNT(*) FROM orders JOIN products ON orders.product = products.id WHERE orders.status != 'returned' GROUP BY products.category ORDER BY revenue DESC LIMIT 5",
        "SELECT cities.region, customers.age, COUNT(*) AS n, AVG(cities.pop / 1000) FROM customers JOIN cities ON cities.id = customers.city WHERE customers.age > 70 GROUP BY cities.region, customers.age ORDER BY cities.region, n DESC",
        "SELECT cust, COUNT(*) AS n, SUM(qty) AS items, MAX(day) FROM orders GROUP BY cust ORDER BY n DESC, items DESC, cust LIMIT 10",
        "SELECT product, status, COUNT(*), SUM(qty) FROM orders GROUP BY product, status ORDER BY 3 DESC, 1, 2 LIMIT 10",
        "SELECT orders.id, customers.name, products.name, products.price * orders.qty AS amount FROM orders JOIN customers ON orders.cust = customers.id JOIN products ON orders.product = products.id WHERE orders.status = 'paid' ORDER BY amount DESC, orders.id LIMIT 10",
        "SELECT id, cust, qty * day % 97 AS mix FROM orders WHERE NOT status = 'new' AND (day % 3 = 0 OR qty > 8) ORDER BY mix DESC, id LIMIT 5",
        "SELECT orders.id, orders.qty, products.id, products.name FROM orders JOIN products ON products.stock = orders.qty WHERE orders.cust = 4242 ORDER BY 1, 3",
        "EXPLAIN SELECT orders.id, products.id FROM orders JOIN products ON products.stock = orders.qty WHERE orders.cust = 4242",
        "EXPLAIN SELECT * FROM orders WHERE day = 100",
        "CREATE INDEX ON orders (day)",
        "EXPLAIN SELECT * FROM orders WHERE day = 100",
        "SELECT COUNT(*), SUM(qty), MIN(id), MAX(id) FROM orders WHERE day = 100",
        "INSERT INTO customers VALUES (30001, 'Zed Newman', 7, 33, 'gold')",
        "insert into orders values (300002, 30001, 2, -3, 250, 'paid');",
        "SELECT * FROM orders WHERE cust = 30001",
        "UPDATE customers SET city = 8, age = age + 1 WHERE id = 30001",
        "SELECT id, name, city, age FROM customers WHERE city = 8 AND name STARTS 'Zed'",
        "UPDATE orders SET status = 'returned', qty = qty * 2 WHERE cust = 30001 AND day > 200",
        "SELECT id, qty, day, status FROM orders WHERE cust = 30001 ORDER BY id",
        "CREATE INDEX ON customers (tier)",
        "UPDATE customers SET tier = 'diamond' WHERE city = 3 AND age > 75",
        "EXPLAIN SELECT tier, COUNT(*) FROM customers WHERE tier = 'diamond' GROUP BY tier",
        "SELECT tier, COUNT(*), MIN(age), MAX(id) FROM customers WHERE tier = 'diamond' GROUP BY tier",
        "DELETE FROM orders WHERE day = 100 AND qty > 5",
        "SELECT COUNT(*), SUM(qty) FROM orders WHERE day = 100",
        "DELETE FROM customers WHERE id = 30001",
        "SELECT orders.id, customers.name FROM orders JOIN customers ON orders.cust = customers.id WHERE orders.cust = 30001",
        "SELECT COUNT(*), SUM(qty), MIN(qty), MAX(qty), AVG(qty) FROM orders WHERE qty > 100",
        "SELECT name FROM customers WHERE",
        "SELECT id FROM cities LIMIT 3 4",
        "SELECT * FROM users",
        "SELECT orders.x FROM orders",
        "SELECT id FROM orders JOIN customers ON orders.cust = customers.id LIMIT 3",
        "SELECT name + 1 FROM customers LIMIT 1",
        "SELECT id FROM products WHERE price > 10 AND category = 5",
        "SELECT name FROM customers WHERE COUNT(*) > 1",
        "SELECT SUM(MAX(qty)) FROM orders",
        "INSERT INTO cities VALUES (41, 'Nowhere')",
        "CREATE INDEX ON orders (cust)",
    };
}

void index(table::Db& db, const std::string& name, const std::string& col) {
    table::Table& t = *db.tables[table::find_table(db, name)];
    table::create_index(t, table::col_index(t, col));
}

table::Db load_db() {
    data::Dataset d = data::generate();
    table::Db db = table::new_db();
    db.tables.push_back(data::load("cities", d.cities));
    db.tables.push_back(data::load("customers", d.customers));
    db.tables.push_back(data::load("products", d.products));
    db.tables.push_back(data::load("orders", d.orders));
    index(db, "cities", "id");
    index(db, "customers", "id");
    index(db, "customers", "city");
    index(db, "products", "id");
    index(db, "products", "category");
    index(db, "orders", "cust");
    index(db, "orders", "product");
    return db;
}

// integer cell of a result: column c of the i-th shown row
std::int64_t int_at(const exec::Result& r, int c, int i) {
    return r.ints[c][r.order[i]];
}

std::int64_t checksum1(table::Db& db) {
    std::int64_t sum = 0;
    for (int c = 1; c < 400; ++c) {
        int cust = c * 71 % 30000 + 1;
        exec::Result r = exec::execute(db, "SELECT COUNT(*), SUM(qty), MAX(day) FROM orders WHERE cust = " +
                                               std::to_string(cust));
        std::int64_t v = int_at(r, 0, 0) + 7 * int_at(r, 1, 0) + 13 * int_at(r, 2, 0);
        sum = (sum * 31 + v) % MOD;
    }
    return sum;
}

std::int64_t checksum2(table::Db& db) {
    std::int64_t sum = 0;
    for (int p = 1; p < 60; ++p) {
        int product = p * 37 % 3000 + 1;
        exec::Result r = exec::execute(db, "SELECT customers.tier, SUM(orders.qty) FROM orders JOIN customers ON "
                                           "orders.cust = customers.id WHERE orders.product = " +
                                               std::to_string(product) + " GROUP BY customers.tier ORDER BY 1");
        for (int i = 0; i < exec::row_count(r); ++i) {
            const std::string& tier = r.texts[0][r.order[i]];
            sum = (sum * 31 + static_cast<std::int64_t>(tier.size()) + int_at(r, 1, i)) % MOD;
        }
    }
    return sum;
}

void print(const std::string& line) {
    std::cout << line << '\n';
}

}  // namespace

int main() {
    std::ios::sync_with_stdio(false);
    table::Db db = load_db();
    std::vector<std::string> stmts = script();
    for (std::size_t i = 0; i < stmts.size(); ++i) {
        print("== Q" + std::to_string(i + 1) + ": " + stmts[i]);
        for (const std::string& line : report::format_result(exec::execute(db, stmts[i]))) {
            print(line);
        }
    }
    print("checksum1 " + std::to_string(checksum1(db)));
    print("checksum2 " + std::to_string(checksum2(db)));
    for (const std::string& line : report::region_report(db)) {
        print(line);
    }
    return 0;
}
