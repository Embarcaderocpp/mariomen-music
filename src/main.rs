mod cli;
mod music;
mod video;
use std::error::Error;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() {
    if let Err(e) = cli::run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
