//! Shared dictionary inputs: the Swedish word list the typing model is
//! built from (`src/bin/hextm.rs`), and the HXTM writer.

use std::collections::HashMap;

pub mod hxtm;

use hyvel_core::predict::policy::is_wordlike;

pub const SV_TRAIN: &[&str] = &[
    "stats_GP2013.txt.zip",
    "stats_BLOGGMIX2017.txt.zip",
    "stats_familjeliv-allmanna-noje.csv.zip",
    "stats_flashback-dator.csv.zip",
];
const SV_MAX_WORDS: usize = 200_000;
const SV_MIN_COUNT: u64 = 5;

/// Word-form counts of one Språkbanken statistics file (summed over POS).
#[expect(clippy::expect_used, reason = "Offline pinned-corpus builder deliberately stops with a diagnostic when its decompressor is unavailable; never called by the IME")]
pub fn read_sv_counts(path: &str) -> HashMap<String, u64> {
    let out = std::process::Command::new("unzip")
        .arg("-p")
        .arg(path)
        .output()
        .expect("unzip is required");
    assert!(
        out.status.success(),
        "cannot read {path}; run fetch-data.sh"
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let mut counts: HashMap<String, u64> = HashMap::new();
    for (i, line) in text.lines().enumerate() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 || (i == 0 && cols[0] == "token") {
            continue;
        }
        // .txt: token POS lemma compound count per-million; .csv: … count last.
        let count = if path.ends_with(".txt.zip") {
            cols[4]
        } else {
            cols[cols.len() - 1]
        };
        if let Ok(c) = count.trim().parse::<u64>() {
            *counts.entry(cols[0].to_string()).or_default() += c;
        }
    }
    counts
}

pub fn fold(w: &str) -> String {
    w.chars()
        .map(|c| match c {
            'å' | 'ä' => 'a',
            'ö' => 'o',
            'é' => 'e',
            _ => c,
        })
        .collect()
}

/// The Swedish word list (display form, frequency per billion), most
/// frequent first; `data` is the directory holding `sv/stats_*`.
#[expect(clippy::unwrap_used, reason = "Each lower-case grouping is created only while pushing a word variant, so variants is nonempty")]
pub fn sv_words(data: &str) -> Vec<(String, f64)> {
    let mut per_billion: HashMap<String, f64> = HashMap::new();
    let mut raw: HashMap<String, u64> = HashMap::new();
    for f in SV_TRAIN {
        let counts = read_sv_counts(&format!("{data}/sv/{f}"));
        let total: u64 = counts.values().sum();
        for (w, c) in counts {
            *raw.entry(w.clone()).or_default() += c;
            *per_billion.entry(w).or_default() +=
                c as f64 / total as f64 * 1e9 / SV_TRAIN.len() as f64;
        }
    }
    // Merge case variants: keep the capitalised form only when it dominates.
    type WordVariants = (f64, u64, Vec<(String, f64)>);
    let mut by_lower: HashMap<String, WordVariants> = HashMap::new();
    // Sorted so float sums over case variants are reproducible.
    let mut per_billion: Vec<(String, f64)> = per_billion.into_iter().collect();
    per_billion.sort_by(|a, b| a.0.cmp(&b.0));
    for (w, f) in per_billion {
        if !is_wordlike(&w) || w.chars().count() > 30 {
            continue;
        }
        let e = by_lower.entry(w.to_lowercase()).or_default();
        e.0 += f;
        e.1 += raw[&w];
        e.2.push((w, f));
    }
    let mut words: Vec<(String, f64)> = by_lower
        .into_iter()
        .filter(|(_, (_, n, _))| *n >= SV_MIN_COUNT)
        .map(|(lower, (f, _, variants))| {
            let best = variants
                .iter()
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .unwrap();
            let display = if best.0 != lower && best.1 >= 0.75 * f {
                best.0.clone()
            } else {
                lower
            };
            (display, f)
        })
        .collect();
    // Drop diacritic-less typo variants of much more frequent words.
    let mut best_by_fold: HashMap<String, f64> = HashMap::new();
    for (w, f) in &words {
        let e = best_by_fold.entry(fold(&w.to_lowercase())).or_default();
        *e = e.max(*f);
    }
    words.retain(|(w, f)| {
        let l = w.to_lowercase();
        let has_diacritic = l != fold(&l);
        has_diacritic || best_by_fold[&fold(&l)] < 50.0 * f
    });
    // Deterministic: frequency, then word (reproducible builds).
    words.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    words.truncate(SV_MAX_WORDS);
    words
}

/// Letters of Swedish (and English) words; é and ü occur in Swedish
/// spelling (idé, armé, müsli).
pub fn swedish_letters(w: &str) -> bool {
    w.chars().all(|c| {
        let l = c.to_lowercase().next().unwrap_or(c);
        l.is_ascii_lowercase() || matches!(l, 'å' | 'ä' | 'ö' | 'é' | 'ü' | '\'' | '-')
    }) && !w.ends_with('-')
        && !w.starts_with('-')
}

/// Per billion: at most 2^12 (~4 per million), and a 2^8 ratio.
const DOMINANCE_MAX_OWN_PER_BILLION: f64 = 4096.0;
const DOMINANCE_RATIO: f64 = 256.0;

/// Remove probable misspellings (see the module documentation). Words are
/// compared in lowercase; one edit is a deletion, insertion, substitution
/// or transposition of letters of the Swedish alphabet.
pub fn drop_dominated(words: Vec<(String, f64)>) -> Vec<(String, f64)> {
    let mut freq: HashMap<String, f64> = HashMap::new();
    for (w, f) in &words {
        let e = freq.entry(w.to_lowercase()).or_default();
        *e = e.max(*f);
    }
    let alphabet: Vec<char> = "abcdefghijklmnopqrstuvwxyzåäöé".chars().collect();
    let dominated = |w: &str, f: f64| -> bool {
        if f > DOMINANCE_MAX_OWN_PER_BILLION {
            return false;
        }
        let c: Vec<char> = w.to_lowercase().chars().collect();
        let big = |v: Vec<char>| {
            let s: String = v.into_iter().collect();
            freq.get(&s).is_some_and(|&g| g >= DOMINANCE_RATIO * f)
        };
        for i in 0..c.len() {
            let mut v = c.clone();
            v.remove(i);
            if big(v) {
                return true;
            }
            if i + 1 < c.len() {
                let mut v = c.clone();
                v.swap(i, i + 1);
                if big(v) {
                    return true;
                }
            }
            for &a in &alphabet {
                if a != c[i] {
                    let mut v = c.clone();
                    v[i] = a;
                    if big(v) {
                        return true;
                    }
                }
            }
        }
        for i in 0..=c.len() {
            for &a in &alphabet {
                let mut v = c.clone();
                v.insert(i, a);
                if big(v) {
                    return true;
                }
            }
        }
        false
    };
    words.into_iter().filter(|(w, f)| !dominated(w, *f)).collect()
}

/// Each sentence of Språkbanken's Familjeliv "Allmänna rubriker – Nöje"
/// sentence set (`<data>/sv/familjeliv-allmanna-noje.xml.bz2`), its tokens
/// joined by spaces.
#[expect(clippy::unwrap_used, clippy::expect_used, reason = "Offline corpus streaming stops on decompressor/IO failure rather than emitting partial data; child stdout is explicitly piped")]
pub fn familjeliv_sentences(data: &str, mut f: impl FnMut(&str)) {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let mut child = Command::new("bzip2")
        .arg("-dc")
        .arg(format!("{data}/sv/familjeliv-allmanna-noje.xml.bz2"))
        .stdout(Stdio::piped())
        .spawn()
        .expect("bzip2");
    let mut tokens: Vec<String> = Vec::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        let t = line.trim_start();
        if t.starts_with("<token") {
            if let (Some(s), Some(e)) = (t.find('>'), t.rfind("</token>")) {
                tokens.push(unescape(&t[s + 1..e]));
            }
        } else if t.starts_with("</sentence>") {
            if !tokens.is_empty() {
                f(&tokens.join(" "));
            }
            tokens.clear();
        }
    }
    assert!(child.wait().unwrap().success());
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
