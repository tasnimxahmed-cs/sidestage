//! Checks every scene and preset in a folder, without changing anything.
//!
//!     cargo run -p xair-files --example check -- "path\to\scenes"
//!
//! Each file must be read without errors and be written back as the same bytes.
//! It also lists values that this app would spell differently, which is normal
//! for files made by hand or by a script.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use xair_files::{Document, EditError};

fn main() -> ExitCode {
    let folders: Vec<String> = std::env::args().skip(1).collect();
    let mut files = Vec::new();
    for folder in &folders {
        collect(Path::new(folder), &mut files);
    }
    let mut good = 0;
    let mut problems = Vec::new();
    let mut respelled: BTreeMap<String, usize> = BTreeMap::new();
    for file in &files {
        match check(file, &mut respelled) {
            Ok(()) => good += 1,
            Err(problem) => problems.push(format!("{}\n    {problem}", file.display())),
        }
    }
    println!("{good} of {} files are fine", files.len());
    for problem in &problems {
        println!("{problem}");
    }
    let total: usize = respelled.values().sum();
    println!("{total} values would be spelled differently, in {} ways:", respelled.len());
    let mut ways: Vec<_> = respelled.into_iter().collect();
    ways.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (way, count) in ways.iter().take(60) {
        println!("  {count:>5}  {way}");
    }
    if problems.is_empty() && !files.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|e| e == "scn" || e == "chn") {
            files.push(path);
        }
    }
}

fn check(file: &Path, respelled: &mut BTreeMap<String, usize>) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let document = Document::parse(&bytes).map_err(|e| e.to_string())?;
    if document.to_bytes() != bytes {
        return Err("was not written back as the same bytes".into());
    }
    if let missing @ [_, ..] = document.missing_lines().as_slice() {
        return Err(format!("has lines missing: {}", missing.join(", ")));
    }
    let mut rewritten = document.clone();
    for (address, value) in document.values() {
        // Effect types cannot be edited. Everything else must accept its own value.
        if let Err(error) = rewritten.set(address, &value)
            && error != EditError::EffectType
        {
            return Err(error.to_string());
        }
    }
    let (before, after) = (document.to_bytes(), rewritten.to_bytes());
    let lines = |bytes: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(bytes).lines().map(str::to_owned).collect()
    };
    for (old, new) in lines(&before).iter().zip(lines(&after)) {
        for (old, new) in old.split(' ').zip(new.split(' ')).filter(|(old, new)| old != new) {
            *respelled.entry(format!("{old:>8} -> {new}")).or_default() += 1;
        }
    }
    Ok(())
}
