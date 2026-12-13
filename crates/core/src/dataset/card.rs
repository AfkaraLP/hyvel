//! hex's zero-text typing replay scorecard (`TypingReplayScorecard.swift`,
//! schema 1) over typing-log lines, and the `hex.words` version 1 writer
//! (`docs/specs/hex-words.md`). anomalyco/hex, MIT.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

/// A key with fewer samples is dropped (hex's privacy floor).
const MIN_SAMPLES: u64 = 5;
const CONTROL_KEYS: [&str; 11] = [
    "shift",
    "delete",
    "space",
    "return",
    "hex",
    "globe",
    "emoji",
    "dismiss",
    "layer:letters",
    "layer:numbers",
    "layer:symbols",
];

/// Bivariate Welford sums.
#[derive(Default, Clone, Copy)]
struct Bivariate {
    n: u64,
    mx: f64,
    my: f64,
    m2x: f64,
    m2y: f64,
    m2xy: f64,
}

impl Bivariate {
    fn add(&mut self, x: f64, y: f64) {
        self.n += 1;
        let n = self.n as f64;
        let dx = x - self.mx;
        self.mx += dx / n;
        let dy = y - self.my;
        self.my += dy / n;
        self.m2x += dx * (x - self.mx);
        self.m2y += dy * (y - self.my);
        self.m2xy += dx * (y - self.my);
    }
}

#[derive(Default)]
struct Layout {
    width: Option<f64>,
    orientation: Option<String>,
    centres: HashMap<String, (f64, f64)>,
}

/// The scorecard being built (the fields hex reads; see the module).
#[derive(Default)]
pub struct Scorecard {
    sessions: u64,
    keystrokes: u64,
    words: u64,
    swipes: u64,
    triggered: u64,
    undone: BTreeMap<String, u64>,
    edit_dist: BTreeMap<String, u64>,
    key_dist: BTreeMap<String, u64>,
    retro_undone: u64,
    adaptive: [u64; 3],
    ranks: BTreeMap<String, u64>,
    decode_us: Vec<f64>,
    legacy_ms: Vec<f64>,
    layouts: HashMap<String, Layout>,
    keys: BTreeMap<(String, i64, String, String), BTreeMap<String, Bivariate>>,
    ignored: u64,
    unresolved: u64,
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

fn int(v: &Value) -> Option<i64> {
    num(v)
        .filter(|f| f.abs() < 9e15 && f.round() == *f)
        .map(|f| f as i64)
}

fn bucket(d: i64) -> String {
    if d >= 4 {
        "4plus".into()
    } else {
        d.to_string()
    }
}

/// A logged key id: one character, or a known control key; anything else
/// is never copied.
fn key_id(v: &Value) -> Option<String> {
    let t = v.as_str()?;
    if CONTROL_KEYS.contains(&t) {
        return Some(t.into());
    }
    let l = t.to_lowercase();
    let mut c = l.chars();
    match (c.next(), c.next()) {
        (Some(ch), None) if ch >= ' ' && !ch.is_whitespace() => Some(l),
        _ => None,
    }
}

fn layout_hash(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|h| h.len() == 16 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .map(Into::into)
}

/// `v` to `places` decimals, an integer when whole, never -0.
fn fixed(v: f64, places: i32) -> Value {
    let s = 10f64.powi(places);
    let r = (v * s).round() / s;
    if r == r.trunc() && r.abs() < 9e15 {
        json!(r as i64)
    } else {
        json!(r)
    }
}

/// `n`, `mean`, `p50`, `p95` (nearest rank).
fn summary(values: &[f64], places: i32) -> Value {
    if values.is_empty() {
        return json!({"n": 0});
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let rank = |p: f64| v[((p * n as f64).ceil() as usize).clamp(1, n) - 1];
    json!({
        "n": n, "mean": fixed(v.iter().sum::<f64>() / n as f64, places),
        "p50": fixed(rank(0.5), places), "p95": fixed(rank(0.95), places),
    })
}

impl Scorecard {
    /// One typing-log line (schema 1 only; others are counted and skipped).
    pub fn ingest(&mut self, row: &Value) {
        if !row.is_object() || int(&row["v"]).is_some_and(|v| v != 1) {
            self.ignored += 1;
            return;
        }
        match row["type"].as_str() {
            Some("session_start") => {
                if row["surface"].as_str().is_some_and(|s| s != "full") {
                    return;
                }
                self.sessions += 1;
                let s = &row["settings"];
                for (i, k) in [
                    "adaptiveTouch",
                    "adaptiveTouchActive",
                    "adaptiveTouchHitTest",
                ]
                .iter()
                .enumerate()
                {
                    self.adaptive[i] += u64::from(s[k] == json!(true));
                }
            }
            Some("layout") => {
                let Some(hash) = layout_hash(&row["hash"]) else {
                    return;
                };
                let l = self.layouts.entry(hash).or_default();
                if let Some(w) = num(&row["width"]).filter(|w| *w > 0.0) {
                    l.width = Some(w);
                }
                if let Some(o) = row["orientation"]
                    .as_str()
                    .filter(|o| matches!(*o, "portrait" | "landscape"))
                {
                    l.orientation = Some(o.into());
                }
                for k in row["keys"].as_array().into_iter().flatten() {
                    let f: Vec<f64> = k["frame"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(num)
                        .collect();
                    if let (Some(id), [x, y, w, h]) = (key_id(&k["id"]), f.as_slice()) {
                        l.centres.insert(id, (x + w / 2.0, y + h / 2.0));
                    }
                }
            }
            Some("touch") => self.touch(row),
            Some("edit") => self.edit(row),
            Some("ui") if row["action"] == "swipe_end" => {
                self.swipes += 1;
                let rank = match (int(&row["chosenRank"]), row["chosenRank"].as_str()) {
                    (Some(r), _) if (1..=4).contains(&r) => r.to_string(),
                    (_, Some("miss")) => "miss".into(),
                    _ => "other".into(),
                };
                *self.ranks.entry(rank).or_default() += 1;
                if let Some(ms) = num(&row["ms"]).filter(|m| *m >= 0.0) {
                    self.legacy_ms.push(ms * 1000.0);
                }
            }
            _ => {}
        }
    }

    fn touch(&mut self, row: &Value) {
        let Some(key) = key_id(&row["key"]).filter(|_| row["phase"] == "began") else {
            return;
        };
        self.keystrokes += 1;
        if row.get("under").is_some_and(Value::is_null) {
            return;
        }
        let found = layout_hash(&row["layout"]).and_then(|h| {
            let l = self.layouts.get(&h)?;
            Some((h, l.width?, l.orientation.clone()?))
        });
        let (Some((hash, width, orientation)), Some(x), Some(y)) =
            (found, num(&row["x"]), num(&row["y"]))
        else {
            self.unresolved += 1;
            return;
        };
        let hand = if x < width / 2.0 { "left" } else { "right" };
        let b = (hash, width.round() as i64, orientation, hand.to_string());
        self.keys
            .entry(b)
            .or_default()
            .entry(key)
            .or_default()
            .add(x, y);
    }

    fn edit(&mut self, row: &Value) {
        if row["inserted"]
            .as_str()
            .is_some_and(|i| i.ends_with(' ') || i.ends_with('\n'))
        {
            self.words += 1;
        }
        match row["op"].as_str() {
            Some("autocorrect")
                if row["src"] != "context_model" && row["textReplacement"] != json!(true) =>
            {
                self.triggered += 1;
                if let Some(d) = int(&row["editDist"]).filter(|d| *d >= 0) {
                    *self.edit_dist.entry(bucket(d)).or_default() += 1;
                }
                if let Some(d) = int(&row["keyDist"]).filter(|d| *d >= 0) {
                    *self.key_dist.entry(bucket(d)).or_default() += 1;
                }
            }
            Some("autocorrect_undo") => {
                let src = match row["src"].as_str().or(row["revertedVia"].as_str()) {
                    Some("strip") => "strip",
                    Some("backspace_retroactive") => "backspace",
                    Some("retype") => "retype",
                    _ => "other",
                };
                *self.undone.entry(src.into()).or_default() += 1;
                self.retro_undone += u64::from(src == "backspace");
            }
            Some("insert") if row["src"] == "swipe" => {
                if let Some(us) = num(&row["decode_us"]).filter(|u| *u >= 0.0) {
                    self.decode_us.push(us);
                }
            }
            _ => {}
        }
    }

    /// The scorecard (keys sorted, numbers rounded as hex does).
    pub fn json(&self) -> Value {
        let mut dropped = 0;
        let mut keys = Vec::new();
        for ((hash, width, orientation, hand), stats) in &self.keys {
            let layout = &self.layouts[hash];
            let mut out = BTreeMap::new();
            for (k, b) in stats {
                let Some(&(cx, cy)) = layout.centres.get(k).filter(|_| b.n >= MIN_SAMPLES) else {
                    dropped += 1;
                    continue;
                };
                let d = (b.n - 1) as f64;
                out.insert(
                    k.clone(),
                    json!([
                        b.n,
                        fixed(b.mx - cx, 2),
                        fixed(b.my - cy, 2),
                        fixed(b.m2x / d, 2),
                        fixed(b.m2y / d, 2),
                        fixed(b.m2xy / d, 2)
                    ]),
                );
            }
            if !out.is_empty() {
                keys.push(json!({"layout": hash, "width": width, "orientation": orientation, "hand": hand, "stats": out}));
            }
        }
        let decode = if self.decode_us.is_empty() {
            &self.legacy_ms
        } else {
            &self.decode_us
        };
        json!({
            "schemaVersion": 1, "kind": "typing_replay_scorecard",
            "keyStats": ["n", "meanDx", "meanDy", "varDx", "varDy", "covXy"],
            "counts": {"sessions": self.sessions, "keystrokes": self.keystrokes, "words": self.words,
                "swipes": self.swipes, "layouts": self.layouts.len()},
            "autocorrect": {"triggered": self.triggered, "undone": self.undone, "editDist": self.edit_dist,
                "keyDist": self.key_dist, "retroactiveT1": {"accepted": 0, "undone": self.retro_undone},
                "textReplacement": 0},
            "lm": {"smartContextState": {}, "state": {}, "prefetchMS": {"n": 0}, "deltaLogProb": {"n": 0},
                "changedPick": 0},
            "adaptiveTouch": {"enabledSessions": self.adaptive[0], "activeSessions": self.adaptive[1],
                "hitTestSessions": self.adaptive[2]},
            "swipe": {"chosenRank": self.ranks, "decodeUs": summary(decode, 0)},
            "memory": {"availMB": {"n": 0}},
            "keys": keys, "droppedKeys": dropped, "ignoredLines": self.ignored,
            "unresolvedTouches": self.unresolved,
        })
    }
}

// ---- hex.words ---------------------------------------------------------------

const TERMS: usize = 500;
const TERM_CHARS: usize = 64;

/// The spec's whitespace (Unicode White_Space).
fn spec_space(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

fn hidden(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'
        | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2060}'..='\u{2064}'
        | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}

/// A term cleaned as the spec says (NFC, spaces collapsed), or why a
/// reader would skip it.
fn clean_term(s: &str) -> Result<String, &'static str> {
    let nfc: String = s.nfc().collect();
    let t = nfc
        .split(spec_space)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if t.chars().any(hidden) {
        Err("hiddenCharacters")
    } else if !t.chars().any(|c| {
        use unicode_general_category::{GeneralCategory as G, get_general_category};
        matches!(
            get_general_category(c),
            G::UppercaseLetter
                | G::LowercaseLetter
                | G::TitlecaseLetter
                | G::ModifierLetter
                | G::OtherLetter
                | G::DecimalNumber
                | G::LetterNumber
                | G::OtherNumber
        )
    }) {
        Err("noLetters")
    } else if t.chars().count() > TERM_CHARS {
        Err("tooLong")
    } else {
        Ok(t)
    }
}

/// The personal vocabulary as a `hex.words` version 1 file: its words as
/// terms, most used first (no replacements: Hyvel has none), and how many
/// were left out, by the reason a reader would give.
pub fn hex_words(
    personal: &crate::predict::personal::Personal,
    app: &str,
) -> (Value, BTreeMap<String, u64>) {
    let mut words: Vec<_> = personal.accepted.iter().collect();
    words.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(b.0)));
    let mut terms = Vec::new();
    let mut keys = std::collections::HashSet::new();
    let mut left_out: BTreeMap<String, u64> = BTreeMap::new();
    for (_, w) in words {
        let reason = if terms.len() >= TERMS {
            Err("overLimit")
        } else {
            clean_term(&w.display).and_then(|t| {
                let key = t.to_lowercase().replace('\u{3c2}', "\u{3c3}");
                if keys.insert(key) {
                    Ok(t)
                } else {
                    Err("duplicate")
                }
            })
        };
        match reason {
            Ok(t) => terms.push(json!({ "term": t })),
            Err(r) => *left_out.entry(r.into()).or_default() += 1,
        }
    }
    let mut made_by = json!({"app": "Hyvel"});
    if let Ok(v) = clean_term(app) {
        made_by["version"] = json!(v.chars().take(32).collect::<String>());
    }
    let file = json!({
        "format": "hex.words", "version": 1, "madeBy": made_by,
        "vocabulary": terms, "replacements": [],
    });
    (file, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welford_matches_the_two_pass_sums_and_the_floor_drops_small_keys() {
        let mut card = Scorecard::default();
        card.ingest(&json!({"v": 1, "type": "layout", "hash": "0123456789abcdef", "width": 400,
            "orientation": "portrait", "keys": [{"id": "a", "frame": [0, 0, 40, 50]}, {"id": "s", "frame": [40, 0, 40, 50]}]}));
        for (x, y) in [
            (18.0, 20.0),
            (22.0, 30.0),
            (20.0, 24.0),
            (19.0, 26.0),
            (21.0, 25.0),
        ] {
            card.ingest(&json!({"v": 1, "type": "touch", "phase": "began", "key": "a", "x": x, "y": y, "layout": "0123456789abcdef"}));
        }
        card.ingest(&json!({"v": 1, "type": "touch", "phase": "began", "key": "s", "x": 60, "y": 25, "layout": "0123456789abcdef"}));
        card.ingest(&json!({"v": 2, "type": "touch"}));
        let out = card.json();
        assert_eq!(
            out["keys"][0]["stats"]["a"],
            json!([5, 0, 0, 2.5, 13, 4.75])
        );
        assert!(out["keys"][0]["stats"].get("s").is_none());
        assert_eq!(
            (out["droppedKeys"].clone(), out["ignoredLines"].clone()),
            (json!(1), json!(1))
        );
        assert_eq!(out["counts"]["keystrokes"], 6);
    }

    #[test]
    fn hex_words_cleans_terms_and_leaves_out_what_a_reader_would_skip() {
        let mut p = crate::predict::personal::Personal::new();
        for (key, display, count) in [
            ("github", "GitHub", 3),
            ("zoe\u{308}", "Zoe\u{308}", 2),
            ("--", "--", 9),
        ] {
            p.accepted.insert(
                key.into(),
                crate::predict::personal::Accepted {
                    display: display.into(),
                    count,
                    origin: None,
                },
            );
        }
        let (file, left) = hex_words(&p, "0.7.25-alpha");
        assert_eq!(
            file["vocabulary"],
            json!([{"term": "GitHub"}, {"term": "Zoë"}])
        );
        assert_eq!(file["replacements"], json!([]));
        assert_eq!(
            file["madeBy"],
            json!({"app": "Hyvel", "version": "0.7.25-alpha"})
        );
        assert_eq!(left, BTreeMap::from([("noLetters".to_string(), 1)]));
    }
}
