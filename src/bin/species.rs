//! species writes the game's dex, web/static/data/species.json, from the roster in
//! src/species/roster.json. With --pick it first chooses a new roster from the generator
//! (pokosmari::species::slots), replacing roster.json.
//!
//! Run it from the repository root: cargo run --bin species [-- --pick]

use pokosmari::species;

fn main() {
    let pick = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--pick" | "-pick") => true,
        Some(_) => {
            eprintln!("usage: species [--pick]");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(pick) {
        eprintln!("species: {e}");
        std::process::exit(1);
    }
}

fn run(pick: bool) -> Result<(), String> {
    if pick {
        let r = species::pick(&species::slots())?;
        let b = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?;
        std::fs::write(species::ROSTER_PATH, b + "\n").map_err(|e| e.to_string())?;
        println!(
            "wrote {}; run again without --pick to build the dex from it",
            species::ROSTER_PATH
        );
        return Ok(());
    }
    let r = species::roster()?;
    let d = species::build(&r)?;
    std::fs::write(species::DEX_PATH, species::encode(&d)).map_err(|e| e.to_string())?;
    println!(
        "wrote {}: {} species in {} families",
        species::DEX_PATH,
        d.species.len(),
        r.len()
    );
    Ok(())
}
