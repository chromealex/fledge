// Logs 200,000 messages with a field to a file as JSON lines (log, with a logger that writes serde_json); prints the number of lines.
use log::{warn, Level, Log, Metadata, Record};
use std::io::Write;
use std::sync::Mutex;

struct Json(Mutex<std::fs::File>);

impl Log for Json {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= Level::Info
    }
    fn log(&self, r: &Record) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        let line = serde_json::json!({"time": t.as_millis() as u64, "level": r.level().as_str(), "msg": r.args().to_string()});
        writeln!(self.0.lock().unwrap(), "{line}").unwrap();
    }
    fn flush(&self) {}
}

fn main() {
    let path = format!("{}/json.log", std::env::args().nth(1).unwrap());
    let file = std::fs::File::create(&path).unwrap();
    log::set_boxed_logger(Box::new(Json(Mutex::new(file)))).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    for i in 0..200000 {
        warn!("slow \"request\" n={i}");
    }
    println!("{}", std::fs::read_to_string(&path).unwrap().lines().count());
}
