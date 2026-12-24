//! Shows what loading a scene would change, starting from another scene.
//!
//!     cargo run -p xair-files --example compare -- "before.scn" "after.scn"
//!
//! Reads two files and prints. Nothing is written or sent.

use std::process::ExitCode;

use xair_files::Document;
use xair_files::compare::{changes, warnings};

fn main() -> ExitCode {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [before, after] = paths.as_slice() else {
        eprintln!("Give two scene files: the one to start from, then the one to load.");
        return ExitCode::FAILURE;
    };
    let open = |path: &String| {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        Document::parse(&bytes).map_err(|e| format!("{path}: {e}"))
    };
    let (before, after) = match (open(before), open(after)) {
        (Ok(before), Ok(after)) => (before, after),
        (Err(problem), _) | (_, Err(problem)) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let read = |address: &str| before.get(address);
    let list = changes(&after, "/ch/01", read);
    for warning in warnings(&list, read) {
        println!("WARNING {warning:?}");
    }
    println!("{} changes", list.len());
    for change in &list {
        let before = change.before_text.as_deref().unwrap_or("?");
        println!("{:?}\t{}\t{before} -> {}", change.part, change.address, change.after_text);
    }
    ExitCode::SUCCESS
}
