//! Prints the pretend mixer's opening state as JSON, for the browser preview.
//! `npm run fixture` writes it to src/lib/demo-state.json.

use std::collections::BTreeMap;

fn main() -> Result<(), serde_json::Error> {
    let state: BTreeMap<_, _> = xr18_sim::opening_state().into_iter().collect();
    println!("{}", serde_json::to_string(&state)?);
    Ok(())
}
