fn main() {
    let cities = ["Oslo", "Riga", "Lisbon", "Kyoto", "Austin"];
    let notes = ["", "paid", "cash, card", "said \"later\"", "two\nlines"];
    let mut w = csv::Writer::from_writer(vec![]);
    w.write_record(["id", "city", "amount", "note"]).unwrap();
    for i in 0..1_000_000 {
        let id = i.to_string();
        let amount = format!("{}.{}", i % 5000, i % 100);
        w.write_record([id.as_str(), cities[i % 5], amount.as_str(), notes[i % 5]]).unwrap();
    }
    let out = w.into_inner().unwrap();
    println!("{}", out.len());
}
