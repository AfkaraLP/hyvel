//! Builds Hex's typing model (HXTM v3, `dictgen::hxtm`) for Swedish from
//! Hyvel's pinned Språkbanken sources, and its validity list:
//!
//! `cargo run --release --bin hextm -- <out-dir>` after `./fetch-data.sh`
//! writes `<out-dir>/sv.hextm` and `<out-dir>/sv.valid`.
//!
//! - **Words** (`sv.hextm`): Hyvel's Swedish word list (`dictgen::sv_words`:
//!   Språkbanken's GP2013, Bloggmix 2017, Familjeliv allmänna nöje and
//!   Flashback dator statistics, CC BY 4.0, each corpus's share averaged),
//!   cleaned as the engine dictionary is (`swedish_letters`,
//!   `drop_dominated`: probable misspellings next to a far commoner word),
//!   lower-cased and spelled with a–z, å, ä, ö, é and ü only (no letter
//!   three times in a row); without English that Swedish text borrows: a
//!   word of Hex's English model, or one written without its apostrophe
//!   ("dont", "im"), that LibreOffice's sv_SE Hunspell dictionary rejects
//!   (pinned in `fetch-data.sh`; "sin", "hand", "bra" stay). The
//!   `MAX_WORDS` commonest. A word's cost is its share of those corpora.
//! - **Pairs**: adjacent words of Språkbanken's Familjeliv "Allmänna
//!   rubriker – Nöje" sentence set (CC BY 4.0), lower-cased, both model
//!   words. `P(b | a)` is the pair's count over `a`'s count in the same
//!   sentences; a pair tells over the backoff against the model's own
//!   unigram of `b`, the probability the decoder backs off to. Hex keeps
//!   pairs seen 2,000 times in Google Books 1980–2019 (hundreds of billions
//!   of words); this set is tens of millions, so `MIN_PAIR` is the engine
//!   dictionary's 3 (`ngramgen::MIN_COUNT`). Sentences that are a typing
//!   gate sentence (`crates/core/src/tests/data/typing_gate_sv.tsv`) are
//!   skipped, so the gate stays held out.
//! - **Validity list** (`sv.valid`): the rest of the cleaned list, two
//!   letters or more, as Hex's `build-valid-words.py` makes its lists:
//!   without a model word with an accent changed or left out ("for" beside
//!   "för") and without two model words run together whose stored pair is
//!   ten times as common; each `word<TAB>cost`, sorted by UTF-8 bytes.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use dictgen::hxtm;

const MAX_WORDS: usize = 100_000;
const MIN_PAIR: u64 = 3;
/// `build-capitals.py`'s JOINED.
const JOINED: f64 = 10.0;

/// Spelled with the model's letters, and no letter three times in a row
/// (Swedish writes at most two; "aaaaah" is forum noise).
fn letters(w: &str) -> bool {
    let c: Vec<char> = w.chars().collect();
    !c.is_empty()
        && c.iter()
            .all(|&c| c.is_ascii_lowercase() || matches!(c, 'å' | 'ä' | 'ö' | 'é' | 'ü'))
        && !c.windows(3).any(|t| t[0] == t[1] && t[1] == t[2])
}

fn folded(w: &str) -> String {
    w.chars().map(hxtm::base).collect()
}

/// The gate's Swedish sentences, as Familjeliv's lower-cased words.
fn held_out() -> HashSet<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/core/src/tests/data/typing_gate_sv.tsv"
    );
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.splitn(3, '\t').nth(2))
        .map(str::to_lowercase)
        .collect()
}

/// English as typed: the words of Hex's English model (`en.hextm`), and
/// each written without its apostrophe ("dont", "im", "thats"). Not
/// `en.valid`: its rare spellings are largely abbreviations every language
/// writes ("pga", "mkt", "ab").
fn english_spellings() -> Result<HashSet<String>, String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../android/app/src/main/assets/typing/en.hextm"
    );
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let words = hxtm::read(&bytes, "en")?.words;
    let bare = words.iter().map(|w| w.replace('\'', ""));
    Ok(bare.chain(words.iter().cloned()).collect())
}

/// Whether LibreOffice's sv_SE Hunspell dictionary accepts a lower-case
/// spelling, as written or with a capital (a name).
fn hunspell_sv() -> Result<impl Fn(&str) -> bool, String> {
    let read = |f: &str| {
        std::fs::read_to_string(format!("data/sv/{f}"))
            .map_err(|e| format!("{f}: {e}; run fetch-data.sh"))
    };
    let dict = spellbook::Dictionary::new(&read("sv_SE.aff")?, &read("sv_SE.dic")?)
        .map_err(|e| format!("sv_SE: {e}"))?;
    Ok(move |w: &str| {
        let mut c = w.chars();
        let capital: String = c
            .next()
            .map(|f| f.to_uppercase().chain(c).collect())
            .unwrap_or_default();
        dict.check(w) || dict.check(&capital)
    })
}

fn main() -> Result<(), String> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("usage: hextm <out-dir>")?);
    // ---- words ----
    let listed = dictgen::sv_words("data");
    let cleaned = dictgen::drop_dominated(
        listed
            .into_iter()
            .filter(|(w, _)| dictgen::swedish_letters(w))
            .collect(),
    );
    let mut per_billion: HashMap<String, f64> = HashMap::new();
    for (w, f) in cleaned {
        let w = w.to_lowercase();
        if letters(&w) {
            *per_billion.entry(w).or_default() += f;
        }
    }
    let mut ranked: Vec<(String, f64)> = per_billion.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let english = english_spellings()?;
    let swedish = hunspell_sv()?;
    let mut dropped = Vec::new();
    ranked.retain(|(w, _)| {
        let foreign = english.contains(w) && !swedish(w);
        if foreign {
            dropped.push(w.clone());
        }
        !foreign
    });
    eprintln!(
        "sv: {} English spellings sv_SE rejects dropped, commonest: {}",
        dropped.len(),
        dropped
            .iter()
            .take(40)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    );
    let rest = ranked.split_off(MAX_WORDS.min(ranked.len()));
    let words: HashMap<String, f64> = ranked.iter().map(|(w, f)| (w.clone(), f / 1e9)).collect();
    eprintln!(
        "sv: {} model words, {} more listed",
        words.len(),
        rest.len()
    );

    // ---- pairs ----
    let held = held_out();
    let id: HashMap<&str, u32> = ranked
        .iter()
        .enumerate()
        .map(|(i, (w, _))| (w.as_str(), i as u32))
        .collect();
    let mut seen: HashMap<u64, u64> = HashMap::new();
    let mut context = vec![0u64; ranked.len()];
    let (mut sentences, mut skipped) = (0u64, 0u64);
    dictgen::familjeliv_sentences("data", |s| {
        let lower = s.to_lowercase();
        let plain: Vec<&str> = lower
            .split(' ')
            .filter(|t| t.chars().all(char::is_alphabetic))
            .collect();
        if held.contains(&plain.join(" ")) {
            skipped += 1;
            return;
        }
        sentences += 1;
        let ids: Vec<Option<u32>> = lower.split(' ').map(|t| id.get(t).copied()).collect();
        for (i, a) in ids.iter().enumerate() {
            let Some(a) = *a else { continue };
            context[a as usize] += 1;
            if let Some(Some(b)) = ids.get(i + 1) {
                *seen.entry(u64::from(a) << 32 | u64::from(*b)).or_default() += 1;
            }
        }
    });
    eprintln!(
        "sv: {sentences} Familjeliv sentences ({skipped} gate sentences skipped), {} distinct pairs",
        seen.len()
    );
    let pairs: HashMap<(String, String), u64> = seen
        .into_iter()
        .filter(|&(_, c)| c >= MIN_PAIR)
        .map(|(k, c)| {
            (
                (
                    ranked[(k >> 32) as usize].0.clone(),
                    ranked[(k & 0xffff_ffff) as usize].0.clone(),
                ),
                c,
            )
        })
        .collect();
    let context: HashMap<String, u64> = ranked
        .iter()
        .zip(context)
        .filter(|&(_, c)| c > 0)
        .map(|((w, _), c)| (w.clone(), c))
        .collect();
    let model = hxtm::select("sv", &words, &pairs, &context, MIN_PAIR);
    let bytes = hxtm::encode(&model);
    if hxtm::read(&bytes, "sv")? != model || bytes.len() > hxtm::MAX_BYTES {
        return Err("sv.hextm does not read back as written".into());
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    std::fs::write(out.join("sv.hextm"), &bytes).map_err(|e| e.to_string())?;
    eprintln!(
        "sv.hextm: {} words, {} pairs of {} counted, {} bytes",
        model.words.len(),
        model.pairs.len(),
        pairs.len(),
        bytes.len()
    );

    // ---- validity list ----
    let unigram: HashMap<&str, f64> = model
        .words
        .iter()
        .zip(&model.unigram)
        .map(|(w, &c)| (w.as_str(), f64::from(c) / 8.0))
        .collect();
    let stored: HashMap<(&str, &str), f64> = model
        .pairs
        .iter()
        .map(|&(a, b, c)| {
            (
                (
                    model.words[a as usize].as_str(),
                    model.words[b as usize].as_str(),
                ),
                f64::from(c) / 8.0,
            )
        })
        .collect();
    let joined = |w: &str, share: f64| {
        let cuts: Vec<usize> = w.char_indices().map(|(i, _)| i).skip(1).collect();
        cuts.iter().any(|&k| {
            stored
                .get(&(&w[..k], &w[k..]))
                .is_some_and(|p| (-unigram[&w[..k]] - p).exp() >= JOINED * share)
        })
    };
    let twins: HashSet<String> = model.words.iter().map(|w| folded(w)).collect();
    let mut valid: Vec<(String, u8)> = rest
        .iter()
        .filter(|(w, f)| {
            w.chars().count() >= 2 && !twins.contains(&folded(w)) && !joined(w, f / 1e9)
        })
        .map(|(w, f)| {
            (
                w.clone(),
                (8.0 * (1e9 / f).ln()).round_ties_even().min(255.0) as u8,
            )
        })
        .collect();
    valid.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let text: String = valid.iter().map(|(w, c)| format!("{w}\t{c}\n")).collect();
    hxtm::check_valid(&text, &model)?;
    std::fs::write(out.join("sv.valid"), &text).map_err(|e| e.to_string())?;
    eprintln!("sv.valid: {} spellings, {} bytes", valid.len(), text.len());
    Ok(())
}
