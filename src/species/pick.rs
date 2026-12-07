//! Choosing a roster from the generator.

use std::collections::{HashMap, HashSet};

use pokemon_generator::generator::{self, Monster, Options};

use super::{Family, level, usable};

/// Asks [`pick`] for one family: its type, and for the starters an exact number of stages.
#[derive(Clone, Debug)]
pub struct Slot {
    pub type_lock: &'static str,
    pub role: &'static str,
    /// 0: any.
    pub stages: i64,
}

fn slot(type_lock: &'static str, role: &'static str, stages: i64) -> Slot {
    Slot {
        type_lock,
        role,
        stages,
    }
}

/// The roster's shape: three starters, fifty regular families spread over the types the way
/// a region's wild creatures are (more normal, bug, water and flying), and three legendaries.
pub fn slots() -> Vec<Slot> {
    let mut s = vec![
        slot("grass", "starter", 3),
        slot("fire", "starter", 3),
        slot("water", "starter", 3),
    ];
    for (t, n) in [
        ("normal", 4),
        ("bug", 4),
        ("flying", 4),
        ("water", 5),
        ("grass", 4),
        ("fire", 2),
        ("electric", 3),
        ("poison", 2),
        ("ground", 2),
        ("rock", 3),
        ("fighting", 2),
        ("psychic", 2),
        ("ghost", 3),
        ("ice", 2),
        ("dragon", 2),
        ("dark", 2),
        ("steel", 2),
        ("fairy", 2),
    ] {
        for _ in 0..n {
            s.push(slot(t, "", 0));
        }
    }
    s.extend([
        slot("psychic", "legendary", 1),
        slot("electric", "legendary", 1),
        slot("ice", "legendary", 1),
    ]);
    s
}

/// Finds a family for each slot by trying seeds pokosmari-<type>-<n> in order. A family
/// qualifies when usable, legendary exactly when its slot is, every stage's name is new and at
/// most ten letters (the game's name width), and a starter's evolutions are all by level.
pub fn pick(slots: &[Slot]) -> Result<Vec<Family>, String> {
    let mut out = Vec::new();
    let mut taken = HashSet::new();
    let mut tried: HashMap<&str, u32> = HashMap::new();
    for sl in slots {
        let mut found = false;
        while !found {
            let n = tried.entry(sl.type_lock).or_default();
            if *n >= 100_000 {
                break;
            }
            *n += 1;
            let seed = format!("pokosmari-{}-{n}", sl.type_lock);
            let m = generator::generate(&Options {
                seed: seed.clone(),
                type_lock: sl.type_lock.to_string(),
                stage: 1,
            });
            if !usable(&m)
                || m.legendary != (sl.role == "legendary")
                || (sl.stages != 0 && m.stages != sl.stages)
                || (sl.role == "starter" && !all_levels(&m))
            {
                continue;
            }
            let names: Vec<String> = m.evolution.iter().map(|e| e.name.to_lowercase()).collect();
            let fresh = names
                .iter()
                .enumerate()
                .all(|(i, n)| n.len() <= 10 && !taken.contains(n) && !names[..i].contains(n));
            if !fresh {
                continue;
            }
            taken.extend(names);
            out.push(Family {
                seed,
                type_lock: sl.type_lock.to_string(),
                role: sl.role.to_string(),
            });
            found = true;
        }
        if !found {
            return Err(format!("no family found for {sl:?}"));
        }
    }
    Ok(out)
}

fn all_levels(m: &Monster) -> bool {
    m.evolution[1..].iter().all(|e| level(&e.how).is_some())
}
