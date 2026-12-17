// Test data: pseudo random numbers, generation of the four tables as CSV text, and the CSV loader.
use crate::table::{self, Table};

// ---- random numbers and words ----
pub struct Rng {
    state: i64,
    syllables: Vec<&'static str>,
}

impl Rng {
    // a generator with the fixed start state of the benchmark
    pub fn new() -> Rng {
        let syl = "ka lo mi ra to ne su vi de po ri an el or us ix".split(' ').collect();
        Rng { state: 12345, syllables: syl }
    }

    // next raw value, 0 .. 2^31-1
    pub fn next(&mut self) -> i64 {
        self.state = (self.state * 1103515245 + 12345) % 2147483648;
        self.state
    }

    // a value in 0 .. n-1
    pub fn rand(&mut self, n: i32) -> i32 {
        (self.next() / 256 % n as i64) as i32
    }

    // k random syllables, the first letter in upper case
    pub fn word(&mut self, k: i32) -> String {
        let mut w = String::new();
        for _ in 0..k {
            let at = self.rand(16) as usize;
            let s = self.syllables[at];
            w.push_str(s);
        }
        w[0..1].to_ascii_uppercase() + &w[1..]
    }

    // one item of a list of choices
    pub fn pick<'a>(&mut self, choices: &[&'a str]) -> &'a str {
        choices[self.rand(choices.len() as i32) as usize]
    }
}

// ---- generation ----
const N_CITIES: i32 = 40;
const N_CUSTOMERS: i32 = 30000;
const N_PRODUCTS: i32 = 3000;
const N_ORDERS: i32 = 300000;

pub struct Dataset {
    pub cities: String,
    pub customers: String,
    pub products: String,
    pub orders: String,
}

fn regions() -> [&'static str; 5] {
    ["north", "south", "east", "west", "center"]
}

fn tiers() -> [&'static str; 4] {
    ["bronze", "silver", "gold", "platinum"]
}

fn categories() -> [&'static str; 12] {
    ["books", "games", "garden", "tools", "music", "food", "toys", "sport", "home", "office",
        "pets", "beauty"]
}

fn statuses() -> [&'static str; 4] {
    ["new", "paid", "shipped", "returned"]
}

fn cities(r: &mut Rng) -> String {
    let mut lines = vec![String::from("id:int,name:text,region:text,pop:int\n")];
    let reg = regions();
    for i in 1..N_CITIES + 1 {
        let k = 2 + r.rand(2);
        let name = r.word(k);
        let region = r.pick(&reg);
        let pop = 1000 + r.rand(900000);
        lines.push(format!("{},{},{},{}\n", i, name, region, pop));
    }
    lines.concat()
}

fn customers(r: &mut Rng) -> String {
    let mut lines = vec![String::from("id:int,name:text,city:int,age:int,tier:text\n")];
    let tier = tiers();
    for i in 1..N_CUSTOMERS + 1 {
        let first = r.word(2);
        let last = r.word(3);
        let city = 1 + r.rand(N_CITIES);
        let age = 18 + r.rand(60);
        let t = r.pick(&tier);
        lines.push(format!("{},{} {},{},{},{}\n", i, first, last, city, age, t));
    }
    lines.concat()
}

fn products(r: &mut Rng) -> String {
    let mut lines = vec![String::from("id:int,name:text,category:text,price:int,stock:int\n")];
    let cats = categories();
    for i in 1..N_PRODUCTS + 1 {
        let name = r.word(3);
        let cat = r.pick(&cats);
        let price = 100 + r.rand(50000);
        let stock = r.rand(1000);
        lines.push(format!("{},{},{},{},{}\n", i, name, cat, price, stock));
    }
    lines.concat()
}

fn orders(r: &mut Rng) -> String {
    let mut lines = vec![String::from("id:int,cust:int,product:int,qty:int,day:int,status:text\n")];
    let st = statuses();
    for i in 1..N_ORDERS + 1 {
        let cust = 1 + r.rand(N_CUSTOMERS);
        let product = 1 + r.rand(N_PRODUCTS);
        let qty = 1 + r.rand(10);
        let day = r.rand(365);
        let status = r.pick(&st);
        lines.push(format!("{},{},{},{},{},{}\n", i, cust, product, qty, day, status));
    }
    lines.concat()
}

// all four CSV texts, generated in the fixed order cities, customers, products, orders
pub fn generate() -> Dataset {
    let mut r = Rng::new();
    let cities = cities(&mut r);
    let customers = customers(&mut r);
    let products = products(&mut r);
    let orders = orders(&mut r);
    Dataset { cities, customers, products, orders }
}

// ---- CSV loading: the first line is the schema "name:type,...", type int or text ----
// parses a decimal integer with an optional leading minus sign
pub fn parse_long(s: &str) -> i64 {
    let b = s.as_bytes();
    let mut neg = false;
    let mut i = 0;
    if !b.is_empty() && b[0] == b'-' {
        neg = true;
        i = 1;
    }
    let mut v: i64 = 0;
    while i < b.len() {
        v = v * 10 + (b[i] - b'0') as i64;
        i += 1;
    }
    if neg {
        return -v;
    }
    v
}

// Creates a table from CSV text. Empty lines are skipped.
pub fn load(name: &str, text: &str) -> Table {
    let mut t = table::new_table(name);
    let lines: Vec<&str> = text.split('\n').collect();
    for part in lines[0].split(',') {
        let nt: Vec<&str> = part.split(':').collect();
        table::add_column(&mut t, nt[0], nt[1] == "text");
    }
    let n = t.cols.len();
    let mut ints: Vec<i64> = vec![0; n];
    let mut texts: Vec<String> = vec![String::new(); n];
    for line in &lines[1..] {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        for i in 0..n {
            if t.cols[i].is_text {
                texts[i] = fields[i].to_string();
            } else {
                ints[i] = parse_long(fields[i]);
            }
        }
        table::add_row(&mut t, &ints, &texts);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_sequence() {
        let mut r = Rng::new();
        assert_eq!(r.next(), (12345 * 1103515245 + 12345) % 2147483648);
        assert!(r.rand(10) >= 0);
    }

    #[test]
    fn word_is_capitalised() {
        let w = Rng::new().word(3);
        assert_eq!(w.len(), 6);
        assert!(w.as_bytes()[0].is_ascii_uppercase());
    }

    #[test]
    fn parse_numbers() {
        assert_eq!(parse_long("0"), 0);
        assert_eq!(parse_long("123456789012"), 123456789012);
        assert_eq!(parse_long("-42"), -42);
    }

    #[test]
    fn load_csv() {
        let t = load("t", "id:int,name:text\n1,Ann\n2,Bob\n");
        assert_eq!(t.cols.len(), 2);
        assert!(t.cols[1].is_text);
        assert_eq!(t.dead.len(), 2);
        assert_eq!(table::get_text(&t, 1, 1), "Bob");
        assert_eq!(table::get_int(&t, 0, 0), 1);
    }
}
