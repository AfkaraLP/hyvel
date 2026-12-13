//! The emoji picker on the metadata actually packaged in the keyboard:
//! what a search finds, tones under their base, recents order.

use crate::emoji::{EmojiCatalog, RECENT_LIMIT, merge_recent};

const ASSET: &[u8] = include_bytes!("../../../../android/app/src/main/assets/emoji.tsv");

fn packaged() -> EmojiCatalog {
    EmojiCatalog::parse(ASSET).unwrap()
}

fn emoji(catalog: &EmojiCatalog, indices: &[usize]) -> Vec<String> {
    indices
        .iter()
        .map(|&i| catalog.entries()[i].emoji.clone())
        .collect()
}

fn search(catalog: &EmojiCatalog, query: &str) -> Vec<String> {
    emoji(catalog, &catalog.search(query, 300))
}

#[test]
fn search_finds_by_english_and_swedish_names_and_tones_sit_under_their_base() {
    let catalog = packaged();
    assert!(search(&catalog, "woman cod").contains(&"👩‍💻".into()));
    assert!(
        !search(&catalog, "woman coffee").contains(&"👩‍💻".into()),
        "all words match"
    );
    assert!(
        search(&catalog, "karlek").contains(&"❤️".into()),
        "accents optional"
    );
    assert!(search(&catalog, "kaffe").contains(&"☕".into()));
    assert_eq!(search(&catalog, "Sverige")[0], "🇸🇪");
    assert_eq!(search(&catalog, "red heart")[0], "❤️", "exact names first");
    assert_eq!(search(&catalog, "👩🏽‍💻"), ["👩‍💻"], "a tone finds its base");
    let hand = catalog.search("hand", 300);
    assert!(
        hand.iter().all(|&i| catalog.entries()[i].base.is_none()),
        "bases only"
    );
}

#[test]
fn recents_put_the_newest_first_once_and_keep_what_is_unavailable() {
    let catalog = packaged();
    let recent = catalog.recent(&["👍🏽", "legacy-unavailable", "", "❤", "🐈"]);
    assert_eq!(emoji(&catalog, &recent), ["👍🏽", "❤️", "🐈"]);
    let stored = ["👍🏽", "legacy-unavailable", "🐈"];
    assert_eq!(
        merge_recent(&["🐈"], &stored),
        ["🐈", "👍🏽", "legacy-unavailable"]
    );
    let many: Vec<String> = (0..40).map(|i| format!("synthetic-{i}")).collect();
    assert_eq!(
        merge_recent(&many, &stored.map(String::from)).len(),
        RECENT_LIMIT
    );
}
