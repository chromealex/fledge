// Text output: result tables and the final region report.
use std::collections::HashMap;

use crate::exec;
use crate::table::{self, Db, Table};

const MAX_SHOWN: usize = 20;

fn rtrim(s: &str) -> &str {
    s.trim_end_matches(' ')
}

fn spaces(n: usize) -> String {
    " ".repeat(n)
}

fn dashes(n: usize) -> String {
    "-".repeat(n)
}

pub fn pad_right(s: &str, w: usize) -> String {
    s.to_string() + &spaces(w - s.len())
}

pub fn pad_left(s: &str, w: usize) -> String {
    spaces(w - s.len()) + s
}

// text of a cell of the result: column c of stored row r
fn cell(res: &exec::Result, c: usize, r: usize) -> String {
    if res.is_text[c] {
        return res.texts[c][r].clone();
    }
    res.ints[c][r].to_string()
}

// The lines printed for the result of a statement.
pub fn format_result(res: exec::Result) -> Vec<String> {
    if !res.err.is_empty() {
        return vec![format!("error: {}", res.err)];
    }
    if !res.is_table {
        return res.lines;
    }
    let n = res.order.len();
    let shown = n.min(MAX_SHOWN);
    let nc = res.names.len();
    let mut widths: Vec<usize> = Vec::new();
    for c in 0..nc {
        let mut w = res.names[c].len();
        for i in 0..shown {
            w = w.max(cell(&res, c, res.order[i]).len());
        }
        widths.push(w);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut head: Vec<String> = Vec::new();
    let mut rule: Vec<String> = Vec::new();
    for c in 0..nc {
        head.push(pad_right(&res.names[c], widths[c]));
        rule.push(dashes(widths[c]));
    }
    lines.push(rtrim(&head.join(" | ")).to_string());
    lines.push(rule.join("-+-"));
    for i in 0..shown {
        let mut cells: Vec<String> = Vec::new();
        for c in 0..nc {
            let s = cell(&res, c, res.order[i]);
            if res.is_text[c] {
                cells.push(pad_right(&s, widths[c]));
            } else {
                cells.push(pad_left(&s, widths[c]));
            }
        }
        lines.push(rtrim(&cells.join(" | ")).to_string());
    }
    if n > MAX_SHOWN {
        lines.push("...".to_string());
    }
    lines.push(format!("({} rows)", n));
    lines
}

// cents as dollars with two decimals: 123456 -> "1234.56", 5 -> "0.05"
pub fn dollars(cents: i64) -> String {
    let mut sign = "";
    let mut v = cents;
    if v < 0 {
        sign = "-";
        v = -v;
    }
    format!("{}{}.{:02}", sign, v / 100, v % 100)
}

fn table<'a>(db: &'a Db, name: &str) -> &'a Table {
    &db.tables[table::find_table(db, name).unwrap()]
}

// Customers and revenue per region, computed with the table functions directly.
pub fn region_report(db: &Db) -> Vec<String> {
    let regions = ["north", "south", "east", "west", "center"];
    let cities = table(db, "cities");
    let customers = table(db, "customers");
    let products = table(db, "products");
    let orders = table(db, "orders");

    // city id -> region number
    let mut city_region: HashMap<i64, usize> = HashMap::new();
    let c_id = table::col_index(cities, "id").unwrap();
    let c_region = table::col_index(cities, "region").unwrap();
    for r in table::live_rows(cities) {
        let name = table::get_text(cities, r, c_region);
        for (i, region) in regions.iter().enumerate() {
            if *region == name {
                city_region.insert(table::get_int(cities, r, c_id), i);
            }
        }
    }

    // customer id -> region number, and customers per region
    let mut cust_region: HashMap<i64, usize> = HashMap::new();
    let mut counts = vec![0; regions.len()];
    let k_id = table::col_index(customers, "id").unwrap();
    let k_city = table::col_index(customers, "city").unwrap();
    for r in table::live_rows(customers) {
        let city = table::get_int(customers, r, k_city);
        if let Some(&reg) = city_region.get(&city) {
            cust_region.insert(table::get_int(customers, r, k_id), reg);
            counts[reg] += 1;
        }
    }

    // product id -> price
    let mut price: HashMap<i64, i64> = HashMap::new();
    let p_id = table::col_index(products, "id").unwrap();
    let p_price = table::col_index(products, "price").unwrap();
    for r in table::live_rows(products) {
        price.insert(table::get_int(products, r, p_id), table::get_int(products, r, p_price));
    }

    let mut revenue: Vec<i64> = vec![0; regions.len()];
    let o_cust = table::col_index(orders, "cust").unwrap();
    let o_product = table::col_index(orders, "product").unwrap();
    let o_qty = table::col_index(orders, "qty").unwrap();
    let o_status = table::col_index(orders, "status").unwrap();
    for r in table::live_rows(orders) {
        if table::get_text(orders, r, o_status) == "returned" {
            continue;
        }
        let cust = table::get_int(orders, r, o_cust);
        let product = table::get_int(orders, r, o_product);
        if let (Some(&reg), Some(&p)) = (cust_region.get(&cust), price.get(&product)) {
            revenue[reg] += p * table::get_int(orders, r, o_qty);
        }
    }

    let mut lines = vec!["== report".to_string()];
    for (i, region) in regions.iter().enumerate() {
        lines.push(format!("{}: customers={} revenue={}", region, counts[i], dollars(revenue[i])));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dollars_format() {
        assert_eq!(dollars(123456), "1234.56");
        assert_eq!(dollars(5), "0.05");
        assert_eq!(dollars(100), "1.00");
        assert_eq!(dollars(-250), "-2.50");
    }

    #[test]
    fn padding() {
        assert_eq!(pad_left("7", 3), "  7");
        assert_eq!(pad_right("ab", 4), "ab  ");
        assert_eq!(rtrim("a b  "), "a b");
    }
}
