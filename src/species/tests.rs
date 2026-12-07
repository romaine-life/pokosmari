use std::collections::HashMap;

use super::*;

/// The committed dex is what the roster builds at the pinned generator: a roster edit or a
/// generator take-up without `cargo run --bin species` fails here.
#[test]
fn committed_dex_is_current() {
    let d = build(&roster().unwrap()).unwrap();
    let want = encode(&d);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DEX_PATH);
    let got = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(
        got == want,
        "{DEX_PATH} is stale: run cargo run --bin species"
    );
}

#[test]
fn dex_is_whole() {
    let d = build(&roster().unwrap()).unwrap();
    let by_id: HashMap<&str, &Species> = d.species.iter().map(|s| (s.id.as_str(), s)).collect();
    let (mut starters, mut legends) = (0, 0);
    for s in &d.species {
        assert_eq!(
            s.sprite.pixels.len(),
            s.sprite.width * s.sprite.height,
            "{}: sprite pixels",
            s.id
        );
        if let Some(e) = &s.evolution {
            let next = by_id.get(e.to.as_str());
            assert!(
                next.is_some_and(|n| n.family == s.family && n.stage == s.stage + 1),
                "{} evolves into {:?}, which isn't its next stage",
                s.id,
                e.to
            );
            assert!(
                (e.level == 0) != e.item.is_empty(),
                "{}: an evolution needs a level or an item",
                s.id
            );
        }
        if s.role == "starter" && s.stage == 1 {
            starters += 1;
        }
        if s.role == "legendary" {
            legends += 1;
        }
    }
    assert_eq!((starters, legends), (3, 3), "starters and legendaries");
}

#[test]
fn reads_levels() {
    assert_eq!(level("Lv. 16"), Some(16));
    assert_eq!(level("Lv. "), None);
    assert_eq!(level("Lv. 1x"), None);
    assert_eq!(level("Leaf Stone"), None);
}
