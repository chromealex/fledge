// Logs 200,000 messages with a field to a file (log + simplelog; a quarter left out by the level); prints the number of lines.
use log::{debug, info, LevelFilter};
use simplelog::{Config, WriteLogger};

fn main() {
    let path = format!("{}/text.log", std::env::args().nth(1).unwrap());
    WriteLogger::init(LevelFilter::Info, Config::default(), std::fs::File::create(&path).unwrap()).unwrap();
    for i in 0..200000 {
        if i % 4 == 0 {
            debug!("skipped {i}");
        } else {
            info!("request done n={i}");
        }
    }
    log::logger().flush();
    println!("{}", std::fs::read_to_string(&path).unwrap().lines().count());
}
