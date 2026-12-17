#include "data.hpp"

namespace data {

namespace {

std::vector<std::string> split(const std::string& s, char sep) {
    std::vector<std::string> out;
    std::size_t start = 0;
    while (true) {
        std::size_t at = s.find(sep, start);
        if (at == std::string::npos) {
            out.push_back(s.substr(start));
            return out;
        }
        out.push_back(s.substr(start, at - start));
        start = at + 1;
    }
}

std::string join(const std::vector<std::string>& parts) {
    std::size_t total = 0;
    for (const std::string& p : parts) {
        total += p.size();
    }
    std::string out;
    out.reserve(total);
    for (const std::string& p : parts) {
        out += p;
    }
    return out;
}

std::string upper(std::string s) {
    for (char& c : s) {
        if (c >= 'a' && c <= 'z') {
            c = static_cast<char>(c - 'a' + 'A');
        }
    }
    return s;
}

std::string str(std::int64_t v) {
    return std::to_string(v);
}

}  // namespace

// ---- random numbers and words ----

// a generator with the fixed start state of the benchmark
Rng new_rng() {
    return Rng{12345, split("ka lo mi ra to ne su vi de po ri an el or us ix", ' ')};
}

// next raw value, 0 .. 2^31-1
std::int64_t next(Rng& r) {
    r.state = (r.state * 1103515245 + 12345) % 2147483648LL;
    return r.state;
}

// a value in 0 .. n-1
int rand(Rng& r, int n) {
    return static_cast<int>(next(r) / 256 % static_cast<std::int64_t>(n));
}

// k random syllables, the first letter in upper case
std::string word(Rng& r, int k) {
    std::string w;
    for (int i = 0; i < k; ++i) {
        w += r.syllables[rand(r, 16)];
    }
    return upper(w.substr(0, 1)) + w.substr(1);
}

// one item of a list of choices
const std::string& pick(Rng& r, const std::vector<std::string>& choices) {
    return choices[rand(r, static_cast<int>(choices.size()))];
}

// ---- generation ----

std::vector<std::string> regions() {
    return {"north", "south", "east", "west", "center"};
}

std::vector<std::string> tiers() {
    return {"bronze", "silver", "gold", "platinum"};
}

std::vector<std::string> categories() {
    return {"books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office",
            "pets", "beauty"};
}

std::vector<std::string> statuses() {
    return {"new", "paid", "shipped", "returned"};
}

namespace {

std::string cities(Rng& r) {
    std::vector<std::string> lines{"id:int,name:text,region:text,pop:int\n"};
    std::vector<std::string> reg = regions();
    for (int i = 1; i < N_CITIES + 1; ++i) {
        std::string name = word(r, 2 + rand(r, 2));
        std::string region = pick(r, reg);
        int pop = 1000 + rand(r, 900000);
        lines.push_back(str(i) + "," + name + "," + region + "," + str(pop) + "\n");
    }
    return join(lines);
}

std::string customers(Rng& r) {
    std::vector<std::string> lines{"id:int,name:text,city:int,age:int,tier:text\n"};
    std::vector<std::string> tier = tiers();
    for (int i = 1; i < N_CUSTOMERS + 1; ++i) {
        std::string first = word(r, 2);
        std::string last = word(r, 3);
        int city = 1 + rand(r, N_CITIES);
        int age = 18 + rand(r, 60);
        std::string t = pick(r, tier);
        lines.push_back(str(i) + "," + first + " " + last + "," + str(city) + "," + str(age) + "," + t + "\n");
    }
    return join(lines);
}

std::string products(Rng& r) {
    std::vector<std::string> lines{"id:int,name:text,category:text,price:int,stock:int\n"};
    std::vector<std::string> cats = categories();
    for (int i = 1; i < N_PRODUCTS + 1; ++i) {
        std::string name = word(r, 3);
        std::string cat = pick(r, cats);
        int price = 100 + rand(r, 50000);
        int stock = rand(r, 1000);
        lines.push_back(str(i) + "," + name + "," + cat + "," + str(price) + "," + str(stock) + "\n");
    }
    return join(lines);
}

std::string orders(Rng& r) {
    std::vector<std::string> lines{"id:int,cust:int,product:int,qty:int,day:int,status:text\n"};
    std::vector<std::string> st = statuses();
    for (int i = 1; i < N_ORDERS + 1; ++i) {
        int cust = 1 + rand(r, N_CUSTOMERS);
        int product = 1 + rand(r, N_PRODUCTS);
        int qty = 1 + rand(r, 10);
        int day = rand(r, 365);
        std::string status = pick(r, st);
        lines.push_back(str(i) + "," + str(cust) + "," + str(product) + "," + str(qty) + "," + str(day) + "," +
                        status + "\n");
    }
    return join(lines);
}

}  // namespace

// all four CSV texts, generated in the fixed order cities, customers, products, orders
Dataset generate() {
    Rng r = new_rng();
    Dataset d;
    d.cities = cities(r);
    d.customers = customers(r);
    d.products = products(r);
    d.orders = orders(r);
    return d;
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----

// parses a decimal integer with an optional leading minus sign
std::int64_t parse_long(const std::string& s) {
    bool neg = false;
    std::size_t i = 0;
    if (!s.empty() && s[0] == '-') {
        neg = true;
        i = 1;
    }
    std::int64_t v = 0;
    while (i < s.size()) {
        v = v * 10 + static_cast<std::int64_t>(s[i] - '0');
        i += 1;
    }
    if (neg) {
        return -v;
    }
    return v;
}

// Creates a table from CSV text. Empty lines are skipped.
table::TablePtr load(const std::string& name, const std::string& text) {
    table::TablePtr t = table::new_table(name);
    std::vector<std::string> lines = split(text, '\n');
    for (const std::string& part : split(lines[0], ',')) {
        std::vector<std::string> nt = split(part, ':');
        table::add_column(*t, nt[0], nt[1] == "text");
    }
    std::size_t n = t->cols.size();
    std::vector<std::int64_t> ints(n, 0);
    std::vector<std::string> texts(n, "");
    for (std::size_t li = 1; li < lines.size(); ++li) {
        const std::string& line = lines[li];
        if (line.empty()) {
            continue;
        }
        std::vector<std::string> fields = split(line, ',');
        for (std::size_t i = 0; i < n; ++i) {
            if (t->cols[i].is_text) {
                texts[i] = fields[i];
            } else {
                ints[i] = parse_long(fields[i]);
            }
        }
        table::add_row(*t, ints, texts);
    }
    return t;
}

}  // namespace data
