//! Prints the effect table as JSON, for the interface.
//! `npm run fixture` writes it to src/lib/effects.json.

fn main() -> Result<(), serde_json::Error> {
    println!("{}", serde_json::to_string(xr18_effects::EFFECTS)?);
    Ok(())
}
