//! The typing quality gate: whole held-out sentences typed through the real
//! session and whatever predictor is behind it (`keyboard`), scored on the
//! field's final text, as Hex's Android gate scores its keyboard
//! (`android/benchmark/typing/quality-gate.py` in anomalyco/hex). A fix
//! made to an earlier word when a later one is typed counts, because only
//! the text the editor ends with is read.
//!
//! Per language (`data/typing_gate_{en,sv}.tsv`, 400 Tatoeba sentences no
//! shipped model was built from), each sentence in a new field, Auto
//! language mode as shipped, learning off so every sentence meets the same
//! model:
//!
//! - **Noisy:** each letter tapped off its key centre by a normal spread of
//!   0.3 key width in each direction (the session decides which key it
//!   hits; a tap is pulled back until it lands on a letter key, as Hex's
//!   replay moves one off the letters), plus slips written in: two letters
//!   swapped (3% of words), one left out (3%), an English apostrophe left
//!   out (half the words that have one). Error reduction: of the words
//!   whose taps typed something else, the share that end right. Final word
//!   accuracy: the share of all words that end right.
//! - **Clean:** each sentence typed exactly, on the key centres (Shift for
//!   capitals, å ä ö é and the apostrophe from their hold menus). Correct
//!   words changed: the share that end wrong.
//! - **Accents (Swedish):** typed on the centres with å ä → a, ö → o,
//!   é → e. Accents restored: of the words that had one, the share that end
//!   right. Reported, no threshold.
//! - **Critical cases:** short inputs typed on the centres; the whole field
//!   must read as expected (exact, but a sentence's first letter is
//!   compared without case).
//! - **Missed spaces:** a fifth of the spaces missed, with no tap or on the
//!   bottom-row letter over the space bar ([`missed_spaces`]): the share of
//!   runs that end as their words, and words beside them left alone.
//! - **Learning scenario:** a typist who lands consistently off each key
//!   (`habit`), before and after adaptive touch learned from them
//!   ([`learning`]): error reduction must rise, correct words changed not.
//!
//! Words are compared on a minimum-edit word alignment, without case,
//! trailing punctuation or curly apostrophes. The thresholds are Hex's
//! (`thresholds.json`): error reduction at least 70%, correct words changed
//! at most 0.5%, every critical case. `mise run typing:gate` runs it in
//! release mode and writes `target/typing-gate/summary.tsv` (diffable
//! against `data/typing_gate_baseline.tsv`) and the words behind it.

use std::fmt::Write as _;
use std::path::PathBuf;

use super::TEXT;
use super::agent_log::Doc;
use super::contextual::E;
use super::swipe::Noise;
use crate::action::Modifier;
use crate::config::Config;
use crate::effect::Effect;
use crate::snapshot::snapshot;

/// The keyboard under test. A new predictor is gated by building it here
/// (or behind `E`'s predictor), nothing else changes. `learns`: adaptive
/// touch and word learning on, as shipped (the learning scenario).
fn keyboard(learns: bool) -> E {
    keyboard_in("auto", learns)
}

/// [`keyboard`] in language mode `mode` (`auto` as shipped, `en`, `sv`).
fn keyboard_in(mode: &str, learns: bool) -> E {
    let mut cfg = Config::default_config();
    cfg.language = mode.into();
    (cfg.learn_touch, cfg.learn_words) = (learns, learns);
    let mut e = E::with(cfg, TEXT);
    e.learn = learns;
    e
}

/// The learning scenario's typist: every key hit consistently off its
/// centre, in key widths (thumbs reaching in: the left half's keys right of
/// centre, the right half's left of it, and low), plus the gate's noise.
fn habit(c: char) -> (f32, f32) {
    let left = "qwertasdfgzxcvb".contains(c);
    (if left { 0.22 } else { -0.22 }, 0.15)
}
const TRAIN: usize = 150;
const EVAL: usize = 100;

const SIGMA: f32 = 0.3;
const SWAP: f32 = 0.03;
const DROP: f32 = 0.03;
const DROP_APOSTROPHE: f32 = 0.5;

const MIN_ERROR_REDUCTION: f64 = 70.0;
const MAX_CORRECT_CHANGED: f64 = 0.5;

fn rows(src: &'static str) -> impl Iterator<Item = [&'static str; 3]> {
    src.lines().filter(|l| !l.starts_with('#')).map(|l| {
        let mut cols = l.splitn(3, '\t');
        std::array::from_fn(|_| cols.next().unwrap())
    })
}

struct Sentence {
    id: String,
    text: String,
}

fn sentences(lang: &str) -> Vec<Sentence> {
    let src = match lang {
        "en" => include_str!("data/typing_gate_en.tsv"),
        _ => include_str!("data/typing_gate_sv.tsv"),
    };
    rows(src)
        .map(|[id, _, text]| Sentence {
            id: id.into(),
            text: text.into(),
        })
        .collect()
}

/// A typing session in one field: the session's effects applied to a
/// synthetic editor as the Android host applies them.
struct Typist {
    e: E,
    doc: Doc,
}

impl Typist {
    fn new() -> Typist {
        Typist::with(keyboard(false))
    }

    fn with(e: E) -> Typist {
        Typist {
            e,
            doc: Doc::default(),
        }
    }

    fn field(&mut self) {
        let fx = self.e.s.finish_input();
        self.e.pump(fx);
        self.doc = Doc::default();
        let fx = super::open(&mut self.e.s, TEXT, "");
        let fx = self.e.pump(fx);
        self.host(fx);
    }

    fn host(&mut self, fx: Vec<Effect>) {
        self.e.host(&mut self.doc, fx);
    }

    fn shift(&self) -> u8 {
        self.e.s.modifier_state(Modifier::Shift)
    }

    /// Shift for a capital the session has not shifted already. A small
    /// letter is typed as the keyboard stands (a typist leaves a sentence's
    /// automatic capital on).
    fn case(&mut self, upper: bool) {
        if upper && self.shift() == 0 {
            let fx = self.e.key("shift");
            self.host(fx);
        }
    }

    /// One character: a letter tapped `(dx, dy)` keys off its centre (moved
    /// back toward the centre until it lands on a letter key), the others
    /// from their hold menus.
    fn char(&mut self, c: char, dx: f32, dy: f32) {
        let lower = c.to_lowercase().next().unwrap_or(c);
        if c.is_alphabetic() {
            self.case(c.is_uppercase());
        }
        let shown = if self.shift() > 0 {
            c.to_uppercase().to_string()
        } else {
            c.to_string()
        };
        let fx = match lower {
            'å' | 'ä' => self.e.alt("a", &shown),
            'ö' => self.e.alt("o", &shown),
            'é' => self.e.alt("e", &shown),
            '\'' => self.e.alt("c", "'"),
            _ => {
                let label = lower.to_string();
                let (dx, dy) = self.on_a_letter(&label, dx, dy);
                self.e.tap(&label, dx, dy)
            }
        };
        self.host(fx);
    }

    fn on_a_letter(&self, label: &str, mut dx: f32, mut dy: f32) -> (f32, f32) {
        let snap = snapshot(&self.e.s);
        let letter = |l: &str| l.chars().count() == 1 && l.chars().all(char::is_alphabetic);
        let Some(k) = snap.keys.iter().find(|k| {
            k.label.to_lowercase() == label
                || k.a11y
                    .split(", ")
                    .next()
                    .is_some_and(|a| a.to_lowercase() == label)
        }) else {
            return (0.0, 0.0);
        };
        // The spread is a distance: the same in both directions, in key widths.
        dy *= k.w / k.h;
        for _ in 0..6 {
            let (x, y) = (k.x + k.w * (0.5 + dx), k.y + k.h * (0.5 + dy));
            let hit = snap
                .keys
                .iter()
                .find(|o| x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h)
                .or_else(|| {
                    snap.keys.iter().min_by(|a, b| {
                        let d = |o: &crate::snapshot::KeySnapshot| {
                            (o.x + o.w / 2.0 - x).powi(2) + (o.y + o.h / 2.0 - y).powi(2)
                        };
                        d(a).total_cmp(&d(b))
                    })
                });
            if hit.is_some_and(|o| letter(&o.label)) {
                return (dx, dy);
            }
            dx /= 2.0;
            dy /= 2.0;
        }
        (0.0, 0.0)
    }

    /// The word being typed, as the editor shows it.
    fn current(&self) -> String {
        match self.doc.composing {
            Some((a, b)) => self.doc.text[a..b].iter().collect(),
            None => {
                let before = self.doc.before();
                before
                    .rsplit(char::is_whitespace)
                    .next()
                    .unwrap_or_default()
                    .to_string()
            }
        }
    }

    fn space(&mut self) {
        let fx = self.e.key("space");
        self.host(fx);
    }

    /// A space the thumb missed onto the bottom letter row: the letter key
    /// above the space bar at `along` (0–1 across the keys over the bar),
    /// `rel` key heights below its centre (a key's lower edge is 0.5).
    fn low_tap(&mut self, along: f32, rel: f32) {
        let snap = snapshot(&self.e.s);
        let letter = |l: &str| l.chars().count() == 1 && l.chars().all(char::is_alphabetic);
        let bar = snap
            .keys
            .iter()
            .find(|k| {
                k.a11y
                    .split(", ")
                    .next()
                    .is_some_and(|a| a.eq_ignore_ascii_case("space"))
            })
            .expect("a space bar");
        let bottom = snap
            .keys
            .iter()
            .filter(|k| letter(&k.label))
            .map(|k| k.y)
            .fold(f32::MIN, f32::max);
        let mut over: Vec<_> = snap
            .keys
            .iter()
            .filter(|k| letter(&k.label) && k.y == bottom)
            .filter(|k| (bar.x..bar.x + bar.w).contains(&(k.x + k.w / 2.0)))
            .collect();
        over.sort_by(|a, b| a.x.total_cmp(&b.x));
        let i = ((along * over.len() as f32) as usize).min(over.len() - 1);
        let k = over[i];
        let x = k.x + k.w * (0.5 + (along * over.len() as f32).fract() * 0.6 - 0.3);
        let fx = self.e.touch(x, k.y + k.h * (0.5 + rel));
        self.host(fx);
    }

    /// Types `words` with the noisy pass's noise and no written slips; each
    /// is followed by its `Gap`. Returns, per word, whether its own letters
    /// typed it, and the field's text.
    fn run_on(&mut self, words: &[Planned]) -> (Vec<bool>, String) {
        self.field();
        let mut right = Vec::new();
        for (w, aims, gap) in words {
            let mut ok = true;
            for (c, &(dx, dy)) in w.chars().zip(aims.iter()) {
                let before = self.current().chars().count();
                self.char(c, dx, dy);
                let now = self.current();
                ok &= now.chars().count() == before + 1
                    && now
                        .chars()
                        .last()
                        .is_some_and(|l| l.to_lowercase().eq(c.to_lowercase()));
            }
            right.push(ok);
            match *gap {
                Gap::Space => self.space(),
                Gap::None => {}
                Gap::Low { along, rel } => self.low_tap(along, rel),
            }
        }
        (right, self.doc.text.iter().collect())
    }

    /// Types the words (each finished with a space) and returns what each
    /// one's taps typed, then the field's text.
    fn sentence(&mut self, words: &[(String, Vec<(f32, f32)>)]) -> (Vec<String>, String) {
        self.field();
        let mut typed = Vec::new();
        for (w, aims) in words {
            for (c, &(dx, dy)) in w.chars().zip(aims.iter()) {
                self.char(c, dx, dy);
            }
            typed.push(self.current());
            self.space();
        }
        (typed, self.doc.text.iter().collect())
    }
}

/// What came after a word in the missed-space scenario.
#[derive(Clone, Copy)]
enum Gap {
    Space,
    /// No tap at all: the next word runs on.
    None,
    /// A tap low on the bottom letter row over the space bar.
    Low {
        along: f32,
        rel: f32,
    },
}

/// A word, where each of its letters is aimed, and what follows it.
type Planned = (String, Vec<(f32, f32)>, Gap);

/// The missed-space scenario: of the spaces between words, `MISSED_SPACE`
/// are missed, `MISSED_NO_TAP` of those with no tap at all and the rest on
/// the letter above the bar, 0.30–0.48 key heights below its centre (the
/// personal dataset's missed spaces: about a sixth no tap, the rest a
/// bottom-row letter tapped at a median 0.45 below its centre, two words a
/// run). Letters carry the noisy pass's noise, with no written slips.
/// English is typed in automatic mode as shipped and in English mode.
const MISSED_SPACE: f32 = 0.2;
const MISSED_NO_TAP: f32 = 0.25;
/// The scenario's floors: runs split at least (the typing core measures
/// 73-83%, the port before hex 05f2229f 51-72%), and words with a space on
/// both sides changed at most (0.08-0.82%; noisy words included).
const MIN_MISSED_SPLIT: f64 = 70.0;
const MAX_ALONE_CHANGED: f64 = 1.0;

#[derive(Default)]
struct Missed {
    /// The language, `en_mode` for English typed in English mode.
    lang: &'static str,
    /// Spaces missed between two words whose letters typed them right.
    runs: usize,
    /// Of those, the runs whose words all end right.
    split: usize,
    /// Of those, by how: no tap, a letter tap.
    runs_no_tap: usize,
    split_no_tap: usize,
    /// Words typed right with a space on both sides.
    alone: usize,
    /// Of those, the words that end wrong (split, joined or changed).
    alone_changed: usize,
    detail: String,
}

impl Missed {
    fn rows(&self) -> Vec<(&'static str, String)> {
        let letter_runs = self.runs - self.runs_no_tap;
        vec![
            ("missed_space_runs", self.runs.to_string()),
            ("missed_space_runs_split", self.split.to_string()),
            (
                "missed_space_split_percent",
                format!("{:.2}", Report::pct(self.split, self.runs)),
            ),
            (
                "missed_space_no_tap_split_percent",
                format!("{:.2}", Report::pct(self.split_no_tap, self.runs_no_tap)),
            ),
            (
                "missed_space_letter_tap_split_percent",
                format!(
                    "{:.2}",
                    Report::pct(self.split - self.split_no_tap, letter_runs)
                ),
            ),
            ("missed_space_alone_words", self.alone.to_string()),
            (
                "missed_space_alone_changed_percent",
                format!("{:.2}", Report::pct(self.alone_changed, self.alone)),
            ),
        ]
    }
}

/// The missed-space scenario over `take` sentences of `lang`, typed in
/// language mode `mode`; reported as `label`.
fn missed_spaces(label: &'static str, lang: &str, mode: &str, take: usize, seed: u64) -> Missed {
    let mut t = Typist::with(keyboard_in(mode, false));
    let mut m = Missed {
        lang: label,
        ..Missed::default()
    };
    let mut n = Noise::new(seed);
    let unit = |n: &mut Noise| (n.next() + 1.0) / 2.0;
    for s in sentences(lang).into_iter().take(take) {
        let reference: Vec<String> = s.text.split(' ').map(str::to_string).collect();
        let refs: Vec<String> = reference.iter().map(|w| norm(w)).collect();
        let last = reference.len() - 1;
        let plan: Vec<Planned> = reference
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let aims = w
                    .chars()
                    .map(|_| {
                        let (x, y) = (n.gauss() * SIGMA, n.gauss() * SIGMA);
                        (x.clamp(-1.5, 1.5), y.clamp(-1.2, 1.2))
                    })
                    .collect();
                let gap = if i < last && unit(&mut n) < MISSED_SPACE {
                    if unit(&mut n) < MISSED_NO_TAP {
                        Gap::None
                    } else {
                        Gap::Low {
                            along: unit(&mut n),
                            rel: 0.30 + 0.18 * unit(&mut n),
                        }
                    }
                } else {
                    Gap::Space
                };
                (w.clone(), aims, gap)
            })
            .collect();
        let (right, text) = t.run_on(&plan);
        let got = ended(&refs, &text);
        let ok = |i: usize| got[i].as_deref() == Some(refs[i].as_str());
        let missed_after = |i: usize| !matches!(plan[i].2, Gap::Space);
        let mut i = 0;
        while i <= last {
            // A run: words joined by missed spaces.
            let mut j = i;
            while j < last && missed_after(j) {
                j += 1;
            }
            if j > i {
                if (i..=j).all(|k| right[k]) {
                    let all = (i..=j).all(ok);
                    let no_tap = (i..j).all(|k| matches!(plan[k].2, Gap::None));
                    m.runs += 1;
                    m.split += usize::from(all);
                    m.runs_no_tap += usize::from(no_tap);
                    m.split_no_tap += usize::from(all && no_tap);
                    if !all {
                        let _ = writeln!(
                            m.detail,
                            "{label}\tmissed\t{}\t{}\t{}\t{}",
                            s.id,
                            refs[i..=j].join(" "),
                            if no_tap { "no tap" } else { "letter tap" },
                            (i..=j)
                                .map(|k| got[k].clone().unwrap_or_default())
                                .collect::<Vec<_>>()
                                .join(" ")
                        );
                    }
                }
            } else if right[i] {
                m.alone += 1;
                if !ok(i) {
                    m.alone_changed += 1;
                    let _ = writeln!(
                        m.detail,
                        "{label}\talone\t{}\t{}\t{}\t{}",
                        s.id,
                        refs[i],
                        refs[i],
                        got[i].clone().unwrap_or_default()
                    );
                }
            }
            i = j + 1;
        }
    }
    m
}

/// A word as compared: lower case, straight apostrophes, no trailing
/// punctuation.
fn norm(w: &str) -> String {
    w.trim_end_matches(['.', ',', '!', '?', ';', ':'])
        .replace('’', "'")
        .to_lowercase()
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(norm)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Minimum word edits, and for each reference word the output word aligned
/// with it (Hex's `align`: ties keep the most exact matches, then the
/// diagonal).
fn align(r: &[String], h: &[String]) -> (usize, Vec<Option<usize>>) {
    let (n, m) = (r.len(), h.len());
    // (edits, -matches)
    let mut s = vec![vec![(0usize, 0i64); m + 1]; n + 1];
    let mut mv = vec![vec![0u8; m + 1]; n + 1]; // 1 pair, 2 delete, 3 insert
    for i in 1..=n {
        s[i][0] = (i, 0);
        mv[i][0] = 2;
    }
    for j in 1..=m {
        s[0][j] = (j, 0);
        mv[0][j] = 3;
    }
    for i in 1..=n {
        for j in 1..=m {
            let same = r[i - 1] == h[j - 1];
            let (d, k) = s[i - 1][j - 1];
            let pair = (d + usize::from(!same), k - i64::from(same));
            let del = (s[i - 1][j].0 + 1, s[i - 1][j].1);
            let ins = (s[i][j - 1].0 + 1, s[i][j - 1].1);
            let (mut best, mut step) = (pair, 1);
            if del < best {
                (best, step) = (del, 2);
            }
            if ins < best {
                (best, step) = (ins, 3);
            }
            s[i][j] = best;
            mv[i][j] = step;
        }
    }
    let mut paired = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        let step = mv[i][j];
        if step == 1 {
            paired[i - 1] = Some(j - 1);
        }
        if step != 3 {
            i -= 1;
        }
        if step != 2 {
            j -= 1;
        }
    }
    (s[n][m].0, paired)
}

/// The output word aligned with each reference word (None: dropped).
fn ended(reference: &[String], text: &str) -> Vec<Option<String>> {
    let out = words(text);
    let (_, paired) = align(reference, &out);
    paired
        .into_iter()
        .map(|p| p.map(|j| out[j].clone()))
        .collect()
}

/// A word written with a slip: two neighbouring letters swapped, one left
/// out, an apostrophe left out.
fn slip(word: &str, n: &mut Noise) -> String {
    let mut c: Vec<char> = word.chars().collect();
    let u = (n.next() + 1.0) / 2.0;
    let pick = |n: &mut Noise, k: usize| (((n.next() + 1.0) / 2.0 * k as f32) as usize).min(k - 1);
    let letters = |a: char, b: char| a.is_alphabetic() && b.is_alphabetic() && a != b;
    if c.len() >= 2 && u < SWAP {
        let at: Vec<usize> = (1..c.len()).filter(|&i| letters(c[i - 1], c[i])).collect();
        if !at.is_empty() {
            let i = at[pick(n, at.len())];
            c.swap(i - 1, i);
        }
    } else if c.len() >= 3 && u < SWAP + DROP {
        // Never the first letter: a typist starts a word on its letter.
        let i = 1 + pick(n, c.len() - 1);
        c.remove(i);
    }
    if c.contains(&'\'') && (n.next() + 1.0) / 2.0 < DROP_APOSTROPHE {
        c.retain(|&x| x != '\'');
    }
    c.into_iter().collect()
}

fn centred(word: &str) -> (String, Vec<(f32, f32)>) {
    aimed(word, &|_| (0.0, 0.0))
}

/// Each letter aimed `offset(letter)` off its key's centre.
fn aimed(word: &str, offset: &dyn Fn(char) -> (f32, f32)) -> (String, Vec<(f32, f32)>) {
    let aims = word
        .chars()
        .map(|c| offset(c.to_lowercase().next().unwrap_or(c)))
        .collect();
    (word.to_string(), aims)
}

fn plain(word: &str) -> String {
    word.chars()
        .map(|c| match c {
            'å' | 'ä' => 'a',
            'Å' | 'Ä' => 'A',
            'ö' => 'o',
            'Ö' => 'O',
            'é' => 'e',
            'É' => 'E',
            _ => c,
        })
        .collect()
}

#[derive(Default)]
struct Report {
    lang: &'static str,
    sentences: usize,
    words: usize,
    typed_wrong: usize,
    fixed: usize,
    typed_right: usize,
    broken_noisy: usize,
    right_noisy: usize,
    raw_edits: usize,
    noisy_edits: usize,
    clean_changed: usize,
    accented: usize,
    restored: usize,
    detail: String,
}

impl Report {
    fn pct(a: usize, b: usize) -> f64 {
        if b == 0 {
            0.0
        } else {
            100.0 * a as f64 / b as f64
        }
    }
    fn error_reduction(&self) -> f64 {
        Self::pct(self.fixed, self.typed_wrong)
    }
    fn correct_changed(&self) -> f64 {
        Self::pct(self.clean_changed, self.words)
    }
    fn accuracy(&self) -> f64 {
        Self::pct(self.right_noisy, self.words)
    }
    fn rows(&self) -> Vec<(&'static str, String)> {
        let mut v = vec![
            ("sentences", self.sentences.to_string()),
            ("reference_words", self.words.to_string()),
            ("noisy_words_typed_wrong", self.typed_wrong.to_string()),
            ("noisy_typed_wrong_fixed", self.fixed.to_string()),
            (
                "error_reduction_percent",
                format!("{:.2}", self.error_reduction()),
            ),
            ("noisy_typed_right_changed", self.broken_noisy.to_string()),
            (
                "noisy_typed_right_changed_percent",
                format!("{:.2}", Self::pct(self.broken_noisy, self.typed_right)),
            ),
            (
                "final_word_accuracy_percent",
                format!("{:.2}", self.accuracy()),
            ),
            (
                "raw_wer_percent",
                format!("{:.2}", Self::pct(self.raw_edits, self.words)),
            ),
            (
                "noisy_wer_percent",
                format!("{:.2}", Self::pct(self.noisy_edits, self.words)),
            ),
            ("clean_correct_changed", self.clean_changed.to_string()),
            (
                "correct_changed_percent",
                format!("{:.2}", self.correct_changed()),
            ),
        ];
        if self.accented > 0 {
            v.push(("accent_words", self.accented.to_string()));
            v.push((
                "accents_restored_percent",
                format!("{:.2}", Self::pct(self.restored, self.accented)),
            ));
        }
        v
    }
}

/// The noisy, clean and (Swedish) accent passes over `take` sentences.
fn measure(lang: &'static str, take: usize, seed: u64) -> Report {
    let set: Vec<Sentence> = sentences(lang).into_iter().take(take).collect();
    let mut t = Typist::new();
    run(&mut t, lang, &set, seed, &|_| (0.0, 0.0), true)
}

/// The passes over `set`, each letter aimed `offset` off its key (the clean
/// pass too) and the noisy pass's noise around that.
fn run(
    t: &mut Typist,
    lang: &'static str,
    set: &[Sentence],
    seed: u64,
    offset: &dyn Fn(char) -> (f32, f32),
    accents: bool,
) -> Report {
    let mut r = Report {
        lang,
        sentences: set.len(),
        ..Report::default()
    };
    let mut n = Noise::new(seed);
    for s in set {
        let reference: Vec<String> = s.text.split(' ').map(str::to_string).collect();
        let refs: Vec<String> = reference.iter().map(|w| norm(w)).collect();
        r.words += refs.len();
        // Noisy taps and written slips.
        let plan: Vec<(String, Vec<(f32, f32)>)> = reference
            .iter()
            .map(|w| {
                let (w, habit) = aimed(&slip(w, &mut n), offset);
                let aims = habit
                    .into_iter()
                    .map(|(x, y)| (x + n.gauss() * SIGMA, y + n.gauss() * SIGMA))
                    .map(|(x, y)| (x.clamp(-1.5, 1.5), y.clamp(-1.2, 1.2)))
                    .collect();
                (w, aims)
            })
            .collect();
        let (typed, text) = t.sentence(&plan);
        let typed: Vec<String> = typed.iter().map(|w| norm(w)).collect();
        r.raw_edits += align(&refs, &typed).0;
        r.noisy_edits += align(&refs, &words(&text)).0;
        let got = ended(&refs, &text);
        for (i, w) in refs.iter().enumerate() {
            let right = got[i].as_deref() == Some(w.as_str());
            let wrong_taps = typed.get(i) != Some(w);
            r.right_noisy += usize::from(right);
            if wrong_taps {
                r.typed_wrong += 1;
                r.fixed += usize::from(right);
            } else {
                r.typed_right += 1;
                r.broken_noisy += usize::from(!right);
            }
            if !right || wrong_taps {
                let _ = writeln!(
                    r.detail,
                    "{lang}\tnoisy\t{}\t{w}\t{}\t{}",
                    s.id,
                    typed.get(i).map_or("", String::as_str),
                    got[i].as_deref().unwrap_or("")
                );
            }
        }
        // Exact, on the centres (or where the typist always lands).
        let plan: Vec<_> = reference.iter().map(|w| aimed(w, offset)).collect();
        let (_, text) = t.sentence(&plan);
        for (w, g) in refs.iter().zip(ended(&refs, &text)) {
            if g.as_deref() != Some(w.as_str()) {
                r.clean_changed += 1;
                let _ = writeln!(
                    r.detail,
                    "{lang}\tclean\t{}\t{w}\t{w}\t{}",
                    s.id,
                    g.unwrap_or_default()
                );
            }
        }
        // Accents left to the keyboard.
        if accents && reference.iter().any(|w| plain(w) != *w) {
            let plan: Vec<_> = reference.iter().map(|w| centred(&plain(w))).collect();
            let (_, text) = t.sentence(&plan);
            for (w, g) in refs.iter().zip(ended(&refs, &text)) {
                if plain(w) != *w {
                    r.accented += 1;
                    let ok = g.as_deref() == Some(w.as_str());
                    r.restored += usize::from(ok);
                    if !ok {
                        let _ = writeln!(
                            r.detail,
                            "{lang}\taccent\t{}\t{w}\t{}\t{}",
                            s.id,
                            plain(w),
                            g.unwrap_or_default()
                        );
                    }
                }
            }
        }
    }
    r
}

/// The learning scenario: the `habit` typist's last `EVAL` sentences of
/// each language typed on a keyboard that learns nothing, then on one that
/// first learned from their first `TRAIN` of each (interleaved, a field per
/// sentence). Returns each language's (before, after) and after how many
/// training sentences adaptive touch read the typist's own centres.
fn learning() -> (Vec<(Report, Report)>, Option<usize>) {
    let langs = [("en", 11), ("sv", 12)];
    let all = langs.map(|(lang, _)| sentences(lang));
    let eval = |t: &mut Typist| -> Vec<Report> {
        langs
            .iter()
            .zip(&all)
            .map(|(&(lang, seed), set)| run(t, lang, &set[set.len() - EVAL..], seed, &habit, false))
            .collect()
    };
    let before = eval(&mut Typist::new());
    let mut t = Typist::with(keyboard(true));
    let mut active = None;
    for i in 0..TRAIN {
        for (k, &(lang, seed)) in langs.iter().enumerate() {
            let _ = run(
                &mut t,
                lang,
                &all[k][i..=i],
                seed + i as u64 * 2,
                &habit,
                false,
            );
        }
        if active.is_none() && t.e.s.learning().touch.in_use() {
            active = Some(i + 1);
        }
    }
    (before.into_iter().zip(eval(&mut t)).collect(), active)
}

/// Each critical case: (name, expected, what the field read).
fn critical() -> Vec<(&'static str, &'static str, String)> {
    let mut t = Typist::new();
    let first_folded = |s: &str| {
        let mut c = s.trim_end().chars();
        c.next()
            .map(|f| f.to_lowercase().chain(c).collect::<String>())
            .unwrap_or_default()
    };
    rows(include_str!("data/typing_gate_critical.tsv"))
        .map(|[name, typed, want]| {
            let plan: Vec<_> = typed.split(' ').map(centred).collect();
            let (_, text) = t.sentence(&plan);
            let got = first_folded(&text);
            (
                name,
                want,
                if got == first_folded(want) {
                    want.to_string()
                } else {
                    text.trim_end().to_string()
                },
            )
        })
        .collect()
}

fn out_dir() -> PathBuf {
    std::env::var_os("TYPING_GATE_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/typing-gate"),
        PathBuf::from,
    )
}

/// The full gate (`mise run typing:gate`).
#[test]
#[ignore = "full sentence gate; run with `mise run typing:gate` (release)"]
fn full_gate() {
    let start = std::time::Instant::now();
    let reports: Vec<Report> = std::thread::scope(|s| {
        let h: Vec<_> = [("en", 1), ("sv", 2)]
            .into_iter()
            .map(|(lang, seed)| s.spawn(move || measure(lang, usize::MAX, seed)))
            .collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let missed: Vec<Missed> = std::thread::scope(|s| {
        let h: Vec<_> = [
            ("en", "en", "auto"),
            ("sv", "sv", "auto"),
            ("en_mode", "en", "en"),
        ]
        .into_iter()
        .zip([21, 22, 21])
        .map(|((label, lang, mode), seed)| {
            s.spawn(move || missed_spaces(label, lang, mode, usize::MAX, seed))
        })
        .collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let cases = critical();
    let (learned, active) = learning();
    let mut summary = String::from(
        "# typing gate: language\tmetric\tvalue (crates/core/src/tests/typing_gate.rs)\n",
    );
    let mut details = String::from("# language\tpass\tsentence id\tintended\ttyped\tfield\n");
    let mut failed = Vec::new();
    eprintln!(
        "Lang  Words  Typed wrong  Reduction  Accuracy  Raw WER  Noisy WER  Changed  Accents"
    );
    for r in &reports {
        for (k, v) in r.rows() {
            let _ = writeln!(summary, "{}\t{k}\t{v}", r.lang);
        }
        details.push_str(&r.detail);
        eprintln!(
            "{:<5} {:>5}  {:>11}  {:>8.2}%  {:>7.2}%  {:>6.2}%  {:>8.2}%  {:>6.2}%  {}",
            r.lang,
            r.words,
            r.typed_wrong,
            r.error_reduction(),
            r.accuracy(),
            Report::pct(r.raw_edits, r.words),
            Report::pct(r.noisy_edits, r.words),
            r.correct_changed(),
            if r.accented > 0 {
                format!("{:.2}%", Report::pct(r.restored, r.accented))
            } else {
                "—".into()
            }
        );
        if r.error_reduction() < MIN_ERROR_REDUCTION {
            failed.push(format!("{}: error reduction", r.lang));
        }
        if r.correct_changed() > MAX_CORRECT_CHANGED {
            failed.push(format!("{}: correct words changed", r.lang));
        }
    }
    eprintln!(
        "missed spaces ({:.1}% of spaces; {:.0}% of those no tap, the rest a letter low over the bar):",
        100.0 * MISSED_SPACE,
        100.0 * MISSED_NO_TAP
    );
    for m in &missed {
        for (k, v) in m.rows() {
            let _ = writeln!(summary, "{}\t{k}\t{v}", m.lang);
        }
        details.push_str(&m.detail);
        eprintln!(
            "  {} runs {} split {:.2}% (no tap {:.2}%, letter tap {:.2}%); words alone changed {:.2}%",
            m.lang,
            m.runs,
            Report::pct(m.split, m.runs),
            Report::pct(m.split_no_tap, m.runs_no_tap),
            Report::pct(m.split - m.split_no_tap, m.runs - m.runs_no_tap),
            Report::pct(m.alone_changed, m.alone)
        );
        if Report::pct(m.split, m.runs) < MIN_MISSED_SPLIT {
            failed.push(format!("{}: missed spaces split", m.lang));
        }
        if Report::pct(m.alone_changed, m.alone) > MAX_ALONE_CHANGED {
            failed.push(format!("{}: words beside missed spaces changed", m.lang));
        }
    }
    eprintln!(
        "learning scenario (a typist off each key's centre; {EVAL} sentences each, before / after {TRAIN} each; adaptive touch in use after {active:?}):"
    );
    for (before, after) in &learned {
        let rows = [
            (
                "error_reduction_percent",
                before.error_reduction(),
                after.error_reduction(),
            ),
            (
                "final_word_accuracy_percent",
                before.accuracy(),
                after.accuracy(),
            ),
            (
                "correct_changed_percent",
                before.correct_changed(),
                after.correct_changed(),
            ),
        ];
        for (k, b, a) in rows {
            let _ = writeln!(summary, "{}\tlearning_{k}\t{b:.2} -> {a:.2}", before.lang);
            eprintln!("  {} {k}: {b:.2}% -> {a:.2}%", before.lang);
        }
        if after.error_reduction() <= before.error_reduction()
            || after.clean_changed > before.clean_changed
        {
            failed.push(format!("{}: learning scenario", before.lang));
        }
    }
    let _ = writeln!(
        summary,
        "all\tlearning_active_after_sentences\t{}",
        active.map_or("never".into(), |n| (2 * n).to_string())
    );
    if active.is_none() {
        failed.push("learning scenario: adaptive touch never in use".into());
    }
    let passed = cases.iter().filter(|(_, want, got)| want == got).count();
    let _ = writeln!(summary, "all\tcritical_passed\t{passed}/{}", cases.len());
    eprintln!("critical cases {passed}/{}:", cases.len());
    for (name, want, got) in &cases {
        let ok = want == got;
        let _ = writeln!(
            summary,
            "all\tcritical\t{}\t{name}",
            if ok { "pass" } else { "FAIL" }
        );
        if !ok {
            eprintln!("  FAIL {name}: want {want:?}, field {got:?}");
            failed.push(format!("critical: {name}"));
        }
    }
    let dir = out_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("summary.tsv"), &summary).unwrap();
    std::fs::write(dir.join("words.tsv"), &details).unwrap();
    eprintln!(
        "{:.0}s; {}",
        start.elapsed().as_secs_f32(),
        dir.join("summary.tsv").display()
    );
    assert!(failed.is_empty(), "typing gate failed: {failed:?}");
}

/// The gate's first sentences of each language and its critical cases, in
/// the normal suite: floors just under the typing core's measurement on
/// this subset, and every critical case.
#[test]
fn gate_subset() {
    // With hex's key geometry (build 78) the typing core measures 79.7% /
    // 93.0% fixed and 2 / 0 correct words changed on these
    // sentences (the LatinIME stack: 68.3% / 65.0%, none changed).
    for (lang, seed, floor, changed) in [("en", 1, 79.0, 2), ("sv", 2, 92.0, 0)] {
        let r = measure(lang, 25, seed);
        eprintln!("{lang}: {:?}", r.rows());
        assert!(r.error_reduction() >= floor, "{lang}: {:?}", r.rows());
        assert!(r.clean_changed <= changed, "{lang}: {}", r.detail);
    }
    let missed: Vec<_> = critical()
        .into_iter()
        .filter(|(_, want, got)| want != got)
        .collect();
    assert!(missed.is_empty(), "{missed:?}");
    // Missed spaces in the first 60 sentences: the typing core splits 14
    // of 19 English runs and 16 of 18 Swedish (the port of b174c41f: 11
    // and 11), and changes no word beside them.
    for (label, lang, mode, seed, floor) in
        [("en", "en", "auto", 21, 14), ("sv", "sv", "auto", 22, 16)]
    {
        let m = missed_spaces(label, lang, mode, 60, seed);
        eprintln!("{label}: {:?}", m.rows());
        assert!(
            m.split >= floor && m.alone_changed == 0,
            "{label}: {:?}\n{}",
            m.rows(),
            m.detail
        );
    }
}

#[test]
fn alignment_pairs_the_words_a_split_or_join_leaves() {
    let w = |s: &str| words(s);
    let (edits, paired) = align(&w("see you later"), &w("see you lat er"));
    assert_eq!(edits, 2);
    assert_eq!(&paired[..2], &[Some(0), Some(1)]);
    assert!(paired[2].is_some());
    let (edits, paired) = align(&w("of the day"), &w("ofthe day"));
    assert_eq!(edits, 2);
    assert_eq!(paired[2], Some(1));
    assert_eq!(words("It’s fine."), vec!["it's", "fine"]);
}
