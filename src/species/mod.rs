//! The game's creatures, made by pokemon-generator. The roster (roster.json) names each
//! family by the generator seed and type lock that make it; [`build`] turns it into the dex the
//! game loads, web/static/data/species.json. The generator is pinned in Cargo.toml, so a
//! family only changes when that pin is taken up and the dex is rebuilt
//! (`cargo run --bin species`).

mod pick;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use pokemon_generator::generator::{self, Monster, Options};
use serde::{Deserialize, Serialize, Serializer};

pub use pick::{Slot, pick, slots};

const ROSTER: &str = include_str!("roster.json");

/// Where the dex is committed, relative to the repository root.
pub const DEX_PATH: &str = "web/static/data/species.json";

/// Where the roster is committed, relative to the repository root.
pub const ROSTER_PATH: &str = "src/species/roster.json";

/// One evolution line in the roster: the generator's seed and type lock.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Family {
    pub seed: String,
    #[serde(rename = "type")]
    pub type_lock: String,
    /// "starter", "legendary" or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
}

/// The committed list of families, in dex order.
pub fn roster() -> Result<Vec<Family>, String> {
    serde_json::from_str(ROSTER).map_err(|e| format!("roster.json: {e}"))
}

/// A species' base stats.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Base {
    pub hp: i64,
    pub atk: i64,
    pub def: i64,
    pub spa: i64,
    pub spd: i64,
    pub spe: i64,
}

/// How a species becomes the next stage: at a level, or with an item.
#[derive(Clone, Debug, Serialize)]
pub struct Evolution {
    pub to: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub level: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub item: String,
}

/// The generator's sprite, its pixels packed one base-36 digit per pixel, row by row (0 is
/// transparent).
#[derive(Clone, Debug, Serialize)]
pub struct Sprite {
    pub width: usize,
    pub height: usize,
    pub palette: Vec<String>,
    pub pixels: String,
}

/// One creature as the game knows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Species {
    /// The name in lower case, how game data names it.
    pub id: String,
    pub num: usize,
    pub name: String,
    pub category: String,
    pub types: Vec<String>,
    pub base: Base,
    pub total: i64,
    pub entry: String,
    #[serde(serialize_with = "number")]
    pub height_m: f64,
    #[serde(serialize_with = "number")]
    pub weight_kg: f64,
    pub body_plan: String,
    /// Index into the roster.
    pub family: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    pub stage: i64,
    pub stages: i64,
    #[serde(skip_serializing_if = "is_false")]
    pub legendary: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evolution: Option<Evolution>,
    pub sprite: Sprite,
}

/// One of the generator's eighteen types.
#[derive(Clone, Debug, Serialize)]
pub struct Type {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// The file the game loads.
#[derive(Clone, Debug, Serialize)]
pub struct Dex {
    pub generator: String,
    pub types: Vec<Type>,
    pub species: Vec<Species>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !b
}

/// A whole number of meters or kilograms is written without a fraction (`2`, not `2.0`), as
/// the committed dex has it.
fn number<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

/// The level an evolution happens at, when the generator says `Lv. <n>`.
fn level(how: &str) -> Option<i64> {
    let n = how.strip_prefix("Lv. ")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// The game's own item for the generator's name of an evolution stone. The generator builds
/// its names from move words, which can match another game's items, so the dex never carries
/// them; a stone missing here has no item in the game.
pub fn stone(how: &str) -> Option<&'static str> {
    match how {
        "Hyper Stone" => Some("Hyper Stone"),
        "Leaf Stone" => Some("Bloomstone"),
        _ => None,
    }
}

/// Whether a family can be in the game: every evolution is by level or by a stone the game
/// has an item for, and it isn't the generator's shiny variant.
pub fn usable(m: &Monster) -> bool {
    if m.shiny {
        return false;
    }
    m.evolution[1..]
        .iter()
        .all(|e| level(&e.how).is_some() || stone(&e.how).is_some())
}

/// Makes the dex from a roster.
pub fn build(roster: &[Family]) -> Result<Dex, String> {
    let mut d = Dex {
        generator: generator::VERSION.to_string(),
        types: generator::types()
            .into_iter()
            .map(|t| Type {
                id: t.id.to_string(),
                name: t.name.to_string(),
                color: t.color.to_string(),
            })
            .collect(),
        species: Vec::new(),
    };
    let mut seen = HashSet::new();
    for (fi, f) in roster.iter().enumerate() {
        let make = |stage| {
            generator::generate(&Options {
                seed: f.seed.clone(),
                type_lock: f.type_lock.clone(),
                stage,
            })
        };
        let first = make(1);
        if !usable(&first) {
            return Err(format!(
                "family {fi} ({}/{}) evolves in a way the game has no item for, or is shiny",
                f.seed, f.type_lock
            ));
        }
        for st in 1..=first.stages {
            let m = make(st);
            let id = m.name.to_lowercase();
            if !seen.insert(id.clone()) {
                return Err(format!(
                    "family {fi} ({}/{}): name {} is taken",
                    f.seed, f.type_lock, m.name
                ));
            }
            let stat = |id: &str| m.stats.iter().find(|s| s.id == id).map_or(0, |s| s.value);
            let evolution = (st < m.stages).then(|| {
                let next = &m.evolution[st as usize];
                Evolution {
                    to: next.name.to_lowercase(),
                    level: level(&next.how).unwrap_or(0),
                    item: if level(&next.how).is_some() {
                        String::new()
                    } else {
                        stone(&next.how).unwrap_or("").to_string()
                    },
                }
            });
            d.species.push(Species {
                id,
                num: d.species.len() + 1,
                name: m.name.clone(),
                category: m.category.clone(),
                types: m.types.iter().map(|t| t.id.to_string()).collect(),
                base: Base {
                    hp: stat("hp"),
                    atk: stat("atk"),
                    def: stat("def"),
                    spa: stat("spa"),
                    spd: stat("spd"),
                    spe: stat("spe"),
                },
                total: m.total,
                entry: m.entry.clone(),
                height_m: m.height_m,
                weight_kg: m.weight_kg,
                body_plan: m.body_plan.to_string(),
                family: fi,
                role: f.role.clone(),
                stage: st,
                stages: m.stages,
                legendary: m.legendary,
                evolution,
                sprite: pack(&m.sprite),
            });
        }
    }
    Ok(d)
}

const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn pack(s: &generator::Sprite) -> Sprite {
    let pixels =
        s.pixels
            .iter()
            .map(|&p| {
                *DIGITS.get(p).unwrap_or_else(|| {
                    panic!("sprite palette index {p} doesn't fit one base-36 digit")
                }) as char
            })
            .collect();
    Sprite {
        width: s.width,
        height: s.height,
        palette: s.palette.clone(),
        pixels,
    }
}

/// The dex as the committed file has it: one species per line, so a change to one family
/// shows as a change to its lines.
pub fn encode(d: &Dex) -> String {
    #[derive(Serialize)]
    struct Head<'a> {
        generator: &'a str,
        types: &'a [Type],
    }
    let head = pokemon_generator::go_json(&Head {
        generator: &d.generator,
        types: &d.types,
    });
    let mut b = head[..head.len() - 1].to_string();
    b.push_str(",\n\"species\": [\n");
    for (i, s) in d.species.iter().enumerate() {
        b.push_str(&pokemon_generator::go_json(s));
        if i < d.species.len() - 1 {
            b.push(',');
        }
        b.push('\n');
    }
    b.push_str("]}\n");
    b
}
