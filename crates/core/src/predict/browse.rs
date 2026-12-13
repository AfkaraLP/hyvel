//! Vocabulary browser projection: search, overlapping category counts,
//! filtering and deterministic ordering, derived on demand from the one
//! authoritative [`Personal`] vocabulary. Nothing here is stored; Android keeps
//! only presentation labels and native list/scroll state.
//!
//! Text semantics deliberately match the Android browser this replaced (Java
//! `String.trim`, `toLowerCase(Locale.ROOT)`, `contains` and `compareTo`), so
//! search and ordering are unchanged for users.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use super::personal::{Personal, WordState};

/// Overlapping browse categories, in Android's spinner order. Serialized
/// names equal the Java enum constant names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Category {
    All,
    Learned,
    Saved,
    Legacy,
    Preferred,
    Never,
    Blocked,
}

impl Category {
    /// Every category, in the order of [`BrowseResult::counts`].
    pub const ALL: [Category; 7] = [
        Category::All,
        Category::Learned,
        Category::Saved,
        Category::Legacy,
        Category::Preferred,
        Category::Never,
        Category::Blocked,
    ];

    /// Categories overlap; explicit saved provenance never implies legacy.
    pub fn contains(self, w: &WordState) -> bool {
        match self {
            Category::All => true,
            Category::Learned => w.learned || w.observations > 0,
            Category::Saved => w.saved && !w.legacy,
            Category::Legacy => w.legacy,
            Category::Preferred => w.preferred.is_some(),
            Category::Never => w.never,
            Category::Blocked => w.suppressed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Sort {
    /// Normalized key, then display word.
    Az,
    /// Exact reverse of [`Sort::Az`].
    Za,
    /// Actual learning frequency descending, then [`Sort::Az`].
    Frequency,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowseQuery {
    pub search: String,
    pub category: Category,
    pub sort: Sort,
}

/// One listed word: the shared per-word state plus its learning frequency.
#[derive(Debug, Serialize)]
pub struct BrowseRow {
    #[serde(flatten)]
    pub state: WordState,
    /// Actual learned/pending observations; 0 for saved or legacy words,
    /// whose stored counts are not learning evidence.
    pub frequency: u32,
}

#[derive(Debug, Serialize)]
pub struct BrowseResult {
    /// The authoritative [`Personal::revision`] this projection was built from.
    pub revision: u64,
    /// Every word in the vocabulary, before search (distinguishes an empty
    /// vocabulary from a search without matches).
    pub total: u32,
    /// Search-matching words per category (in [`Category::ALL`] order),
    /// counted before the selected category filter.
    pub counts: [u32; 7],
    /// Matching words in the selected category, sorted; never capped.
    pub rows: Vec<BrowseRow>,
}

/// Learning frequency: explicit/legacy words carry no learning evidence.
pub fn frequency(w: &WordState) -> u32 {
    if w.saved || w.legacy {
        0
    } else {
        w.observations
    }
}

/// Java `String.trim`: strips leading/trailing chars at or below U+0020 only
/// (not other Unicode whitespace).
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= '\u{20}')
}

/// Curly apostrophes match straight ones.
fn apostrophes(s: &str) -> String {
    s.replace('\u{2019}', "'")
}

/// Search folding: Java `toLowerCase(Locale.ROOT)` (Rust's locale-independent
/// lowercasing, including final sigma) and straight apostrophes.
fn fold(s: &str) -> String {
    apostrophes(&s.to_lowercase())
}

/// Substring search over display word, normalized key and preferred form.
/// The key is already lowercase; it only has its apostrophes folded.
fn matches(w: &WordState, query: &str) -> bool {
    fold(&w.word).contains(query)
        || apostrophes(&w.key).contains(query)
        || w.preferred
            .as_deref()
            .is_some_and(|p| fold(p).contains(query))
}

/// Java `String.compareTo`: lexicographic by UTF-16 code unit. Differs from
/// Rust's code-point order for supplementary characters vs U+E000..U+FFFF.
fn utf16_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn alpha(a: &BrowseRow, b: &BrowseRow) -> Ordering {
    utf16_cmp(&a.state.key, &b.state.key).then_with(|| utf16_cmp(&a.state.word, &b.state.word))
}

/// Projects the current vocabulary for one browse query.
pub fn browse(personal: &Personal, query: &BrowseQuery) -> BrowseResult {
    let search = fold(java_trim(&query.search));
    let states = personal.word_states();
    let total = u32::try_from(states.len()).unwrap_or(u32::MAX);
    let mut counts = [0u32; 7];
    let mut rows = Vec::new();
    for state in states {
        if !matches(&state, &search) {
            continue;
        }
        for (count, category) in counts.iter_mut().zip(Category::ALL) {
            if category.contains(&state) {
                *count = count.saturating_add(1);
            }
        }
        if query.category.contains(&state) {
            rows.push(BrowseRow {
                frequency: frequency(&state),
                state,
            });
        }
    }
    match query.sort {
        Sort::Az => rows.sort_by(alpha),
        Sort::Za => rows.sort_by(|a, b| alpha(b, a)),
        Sort::Frequency => {
            rows.sort_by(|a, b| b.frequency.cmp(&a.frequency).then_with(|| alpha(a, b)))
        }
    }
    BrowseResult {
        revision: personal.revision,
        total,
        counts,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::super::personal::VocabOp;
    use super::*;

    #[test]
    fn the_word_list_shows_every_word_and_search_ignores_case_and_apostrophes() {
        let mut p = Personal::new();
        let words = (0..305).map(|i| format!("word{i:03}"));
        for word in words.chain(["O’Neill", "räksmörgås", "you've"].map(String::from)) {
            p.apply(&VocabOp::Accept { word }).unwrap();
        }
        let find = |search: &str| {
            let q = BrowseQuery {
                search: search.into(),
                category: Category::All,
                sort: Sort::Az,
            };
            browse(&p, &q)
        };
        let keys = |r: BrowseResult| r.rows.into_iter().map(|r| r.state.key).collect::<Vec<_>>();
        assert_eq!(find("").rows.len(), 308, "never capped");
        assert_eq!(keys(find("O'NEILL")), ["o’neill"]);
        assert_eq!(keys(find("YOU’VE")), ["you've"]);
        assert_eq!(keys(find("RÄK")), ["räksmörgås"]);
        assert!(find("rak").rows.is_empty(), "accents are significant");
        let none = find("nothing");
        assert!(
            none.rows.is_empty() && none.total == 308,
            "not an empty vocabulary"
        );
    }
}
