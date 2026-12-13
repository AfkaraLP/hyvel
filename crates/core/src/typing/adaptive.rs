//! What the keyboard learns from typing, on this phone only: where you land
//! on each letter key (adaptive touch), and which corrections you undo.
//!
//! Ported from hex (<https://github.com/anomalyco/hex>, b174c41f,
//! `android/app/src/main/java/ly/anoma/hex/typing/AdaptiveTouch.kt`,
//! `AdaptiveTouchModel.kt`, `AdaptiveTouchLabels.kt`,
//! `AdaptiveTouchStore.kt` and `TypingPreferences.kt`'s rejected fixes),
//! MIT, Copyright (c) 2026 Christopher Langton and the hex authors. See
//! `licenses/hex-MIT.txt`. hex's numbers are kept. What differs: hex follows
//! each keystroke; here the session hands over a finished word with its
//! taps (`Composing::touches`), and an undone correction has already ended
//! (Hyvel's revert puts back the word and its space), so it waits for the
//! next word like any other. hex keeps it in a labs switch, off; Hyvel
//! learns by default. No word, letter or time is kept: per key sums,
//! offsets, hashed correction pairs and, if enabled, one fast-tap gain.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use unicode_normalization::UnicodeNormalization;

use super::Key;
use super::decoder::KeyGrid;
use super::word::lookup;

const CONTEXTS: usize = 8;
const SLOTS: usize = 40;
const BINS: usize = 4;
const FIELDS: usize = 4;
/// Labelled taps per bin: the newest 600–800 count once all four are full.
const BIN_TAPS: u16 = 200;
/// Offsets form from this many labelled taps in a context, and are worked
/// out again every [`PROMOTE_EVERY`] more.
const CANDIDATE_TAPS: u32 = 100;
const PROMOTE_EVERY: u32 = 25;
/// The decoder reads a context's offsets only after this many labelled taps
/// over [`ACTIVE_SESSIONS`] sessions (fields).
const ACTIVE_TAPS: u32 = 400;
const ACTIVE_SESSIONS: u16 = 3;
/// Each axis of an offset stays within this many keycaps and moves at most
/// [`STEP`] at a time.
const BOUND: f32 = 0.3;
const STEP: f32 = 0.05;
/// Prior strengths, in weak-label taps, pulling a key to its row, a row to
/// the keyboard and the keyboard to the drawn centre.
const KEY_PRIOR: f32 = 20.0;
const ROW_PRIOR: f32 = 50.0;
const ALL_PRIOR: f32 = 40.0;
/// The fit check: mean log-likelihood gain per tap and axis, in nats, over
/// the last [`WINDOW`] labels.
const WINDOW: usize = 32;
const MONITOR_MINIMUM: usize = 16;
const DISENGAGE_AXIS: f32 = -0.06;
const DISENGAGE_GAIN: f32 = -0.1;
const SWITCH_AXIS: f32 = -0.08;
const SWITCH_GAIN: f32 = -0.12;
const ENGAGE_AXIS: f32 = -0.02;
/// Label weights: a word kept as typed, a picked suggestion, a retype or an
/// undone fix.
const WEAK: f32 = 1.0;
const PICKED: f32 = 2.0;
const STRONG: f32 = 3.0;
const WEAK_PER_WORD: usize = 12;
/// Taps past this many key pitches from their key are misses, not aims;
/// past [`HUBER_PITCHES`] they count less.
const MISS_PITCHES: f64 = 1.5;
const HUBER_PITCHES: f64 = 0.6;
/// How far an erased tap may be from the key of the letter that replaced it.
const NEIGHBOUR_PITCHES: f64 = 1.25;
const WORD_LIMIT: usize = 32;
const CHANGED_LETTER_LIMIT: usize = 2;
/// Kept every this many labelled taps, and when the field closes.
const SAVE_EVERY: u32 = 400;
/// Correction pairs remembered (hashed), the newest kept.
const PAIRS: usize = 512;

/// FNV-1a, the same on every launch.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h.max(1)
}

/// The letter keys of one letters layer as adaptive touch reads taps on
/// them (hex `TouchPlane`): each letter's key centre and size, its row and
/// the key pitch, in the keys' pixels. `key` names the plane from its keys:
/// the same keys at the same size keep what was learned, any other size or
/// arrangement (folded, unfolded, split, number row) starts from the drawn
/// centres. Offsets are kept in key widths and heights.
#[derive(Debug)]
pub struct Plane {
    key: u64,
    letters: Vec<char>,
    centres: Vec<(f64, f64)>,
    sizes: Vec<(f64, f64)>,
    rows: Vec<usize>,
    /// Letters on two keys (the split halves' shared ones): learned on the
    /// first, never moved.
    duplicated: Vec<bool>,
    pitch: (f64, f64),
    spread: (f64, f64),
}

impl Plane {
    /// The letters of `keys` (as the typing core reads them, `grid` their
    /// centres); `twice`: letters with a second key.
    pub fn new(keys: &[Key], grid: &KeyGrid, twice: &[char]) -> Option<Plane> {
        let mut p = Plane {
            key: 0,
            letters: Vec::new(),
            centres: Vec::new(),
            sizes: Vec::new(),
            rows: Vec::new(),
            duplicated: Vec::new(),
            pitch: (grid.pitch_x, grid.pitch_y),
            spread: grid.spreads(),
        };
        let mut rows: Vec<f64> = Vec::new();
        let mut name = String::new();
        for k in keys.iter().filter(|k| k.w > 0 && k.h > 0) {
            let Some(c) = u32::try_from(k.code).ok().and_then(char::from_u32) else {
                continue;
            };
            if !c.is_alphabetic() || p.letters.contains(&c) || p.letters.len() == SLOTS {
                continue;
            }
            let centre = (
                f64::from(k.x) + f64::from(k.w) / 2.0,
                f64::from(k.y) + f64::from(k.h) / 2.0,
            );
            let row = match rows.iter().position(|y| (y - centre.1).abs() < 1.0) {
                Some(r) => r,
                None => {
                    rows.push(centre.1);
                    rows.len() - 1
                }
            };
            name.push_str(&format!("{c}{},{},{},{};", k.x, k.y, k.w, k.h));
            p.letters.push(c);
            p.centres.push(centre);
            p.sizes.push((f64::from(k.w), f64::from(k.h)));
            p.rows.push(row);
            p.duplicated.push(twice.contains(&c));
        }
        p.key = fnv(name.as_bytes());
        (p.letters.len() >= 2 && p.pitch.0 > 0.0 && p.pitch.1 > 0.0).then_some(p)
    }

    fn slot(&self, c: char) -> Option<usize> {
        self.letters.iter().position(|&l| l == c)
    }

    /// How far (x, y) is from `slot`'s centre, in key pitches.
    fn pitches(&self, x: f64, y: f64, slot: usize) -> f64 {
        let (cx, cy) = self.centres[slot];
        ((x - cx) / self.pitch.0).hypot((y - cy) / self.pitch.1)
    }

    /// The key nearest (x, y): the one a tap there hits.
    fn slot_at(&self, x: f64, y: f64) -> Option<usize> {
        (0..self.letters.len())
            .min_by(|&a, &b| self.pitches(x, y, a).total_cmp(&self.pitches(x, y, b)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Context {
    /// [`Plane::key`]; 0 for a free context.
    geometry: u64,
    regime: u8,
    has_snapshot: bool,
    /// The decoder reads this context's offsets.
    in_use: bool,
    /// Labelled taps go to this grip of its plane.
    learning: bool,
    bin: u8,
    bin_fill: u16,
    sessions: u16,
    last_used: u32,
    accepted: u32,
    session_stamp: u32,
    since_promotion: u32,
}

impl Context {
    fn active_eligible(&self) -> bool {
        self.has_snapshot && self.accepted >= ACTIVE_TAPS && self.sessions >= ACTIVE_SESSIONS
    }
}

fn stat(c: usize, slot: usize, bin: usize) -> usize {
    ((c * SLOTS + slot) * BINS + bin) * FIELDS
}

/// The averages (hex `AdaptiveTouchModel`): sums per key in four rotating
/// bins of [`BIN_TAPS`] labelled taps, for each context (a plane and a
/// grip), and the frozen offsets the decoder reads.
#[derive(Clone)]
struct Model {
    clock: u32,
    session: u32,
    contexts: [Context; CONTEXTS],
    /// [context][slot][bin][W, Σw², Σw·x, Σw·y], in keycaps.
    stats: Vec<f32>,
    /// [context][slot][x, y]: the frozen offsets, in keycaps.
    snapshot: Vec<f32>,
}

impl Default for Model {
    fn default() -> Model {
        Model {
            clock: 0,
            session: 0,
            contexts: [Context::default(); CONTEXTS],
            stats: vec![0.0; CONTEXTS * SLOTS * BINS * FIELDS],
            snapshot: vec![0.0; CONTEXTS * SLOTS * 2],
        }
    }
}

impl Model {
    fn offset(&self, c: usize, slot: usize) -> (f32, f32) {
        let i = (c * SLOTS + slot) * 2;
        (self.snapshot[i], self.snapshot[i + 1])
    }

    fn context(&self, geometry: u64, regime: u8) -> Option<usize> {
        self.contexts
            .iter()
            .position(|c| c.geometry == geometry && c.regime == regime)
    }

    /// The context for a plane and grip, taking the least recently used one
    /// when it is new.
    fn ensure_context(&mut self, geometry: u64, regime: u8) -> usize {
        self.clock += 1;
        if let Some(c) = self.context(geometry, regime) {
            self.contexts[c].last_used = self.clock;
            return c;
        }
        let free = self
            .contexts
            .iter()
            .position(|c| c.geometry == 0)
            .unwrap_or_else(|| {
                (0..CONTEXTS)
                    .min_by_key(|&c| self.contexts[c].last_used)
                    .unwrap_or(0)
            });
        self.clear(free);
        let c = &mut self.contexts[free];
        (c.geometry, c.regime, c.last_used) = (geometry, regime, self.clock);
        free
    }

    fn clear(&mut self, c: usize) {
        self.contexts[c] = Context::default();
        self.stats[stat(c, 0, 0)..stat(c + 1, 0, 0)].fill(0.0);
        self.snapshot[c * SLOTS * 2..(c + 1) * SLOTS * 2].fill(0.0);
    }

    /// One labelled tap, `x` and `y` its offset from its key's centre in
    /// keycaps. A full bin rotates.
    fn add(&mut self, c: usize, slot: usize, x: f32, y: f32, w: f32) {
        let i = stat(c, slot, usize::from(self.contexts[c].bin));
        for (k, v) in [w, w * w, w * x, w * y].into_iter().enumerate() {
            self.stats[i + k] += v;
        }
        let context = &mut self.contexts[c];
        context.accepted += 1;
        context.since_promotion += 1;
        context.bin_fill += 1;
        if context.bin_fill >= BIN_TAPS {
            let next = (usize::from(context.bin) + 1) % BINS;
            context.bin = next as u8;
            context.bin_fill = 0;
            for s in 0..SLOTS {
                self.stats[stat(c, s, next)..stat(c, s, next) + FIELDS].fill(0.0);
            }
        }
    }

    /// Rebuilds a context's offsets from its bins: each key's mean shrunk
    /// toward its row's, the row's toward the keyboard's, that toward zero;
    /// within [`BOUND`], and at most [`STEP`] from the last offsets.
    fn promote(&mut self, c: usize, rows: &[usize]) {
        let slots = rows.len().min(SLOTS);
        let nrows = rows.iter().max().map_or(0, |r| r + 1);
        let (mut key, mut row, mut all) =
            (vec![[0f32; 3]; slots], vec![[0f32; 3]; nrows], [0f32; 3]);
        for s in 0..slots {
            for b in 0..BINS {
                let i = stat(c, s, b);
                key[s][0] += self.stats[i];
                key[s][1] += self.stats[i + 2];
                key[s][2] += self.stats[i + 3];
            }
            for k in 0..3 {
                row[rows[s]][k] += key[s][k];
                all[k] += key[s][k];
            }
        }
        let shrink =
            |sum: f32, w: f32, prior: f32, toward: f32| (sum + prior * toward) / (w + prior);
        let all_x = shrink(all[1], all[0], ALL_PRIOR, 0.0);
        let all_y = shrink(all[2], all[0], ALL_PRIOR, 0.0);
        for s in 0..slots {
            let r = row[rows[s]];
            let row_x = shrink(r[1], r[0], ROW_PRIOR, all_x);
            let row_y = shrink(r[2], r[0], ROW_PRIOR, all_y);
            let new = [
                shrink(key[s][1], key[s][0], KEY_PRIOR, row_x),
                shrink(key[s][2], key[s][0], KEY_PRIOR, row_y),
            ];
            let i = (c * SLOTS + s) * 2;
            for (k, v) in new.into_iter().enumerate() {
                let old = self.snapshot[i + k];
                self.snapshot[i + k] = v.clamp(-BOUND, BOUND).clamp(old - STEP, old + STEP);
            }
        }
        self.contexts[c].has_snapshot = true;
        self.contexts[c].since_promotion = 0;
    }
}

/// One letter of a finished word: where it was tapped, the letter its key
/// typed, and the first tap erased at its place in the word.
#[derive(Clone, Copy, Debug)]
struct Tap {
    x: f64,
    y: f64,
    letter: char,
    erased: Option<(f64, f64, char)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Left as typed.
    Typed,
    /// Left as typed, a word no dictionary has: a typo left in place would
    /// teach its taps toward the keys it missed, so only its retyped letters
    /// teach (hex b8f4b543).
    Unknown,
    /// Kept as typed over an autocorrection.
    Kept,
    /// A suggestion of the same length went in its place.
    Picked,
    /// Autocorrect replaced it: nothing to learn, kept only for its undo.
    Corrected,
}

/// A finished word waiting for the next to show it stood.
#[derive(Clone, Debug)]
struct Span {
    taps: Vec<Tap>,
    labels: Vec<char>,
    outcome: Outcome,
    geometry: u64,
    /// Erased back to its length and retyped, changing at most two letters.
    retyped: bool,
}

/// How a word ended, for [`AdaptiveTouch::finish`].
#[derive(Clone, Copy, Debug)]
pub enum End<'a> {
    /// Left as typed (space, a closing mark); `known` when a dictionary
    /// (the models' words or your own) has it.
    Typed { known: bool },
    /// Autocorrect replaced it; `revised` when it changed the word before too.
    Corrected { revised: bool },
    /// A strip entry went in its place; `over_correction` when it is what
    /// was typed, picked over the fix space would make.
    Picked {
        text: &'a str,
        over_correction: bool,
    },
}

/// Whether `text` ends with the word `letters` (ignoring case), standing alone.
fn ends_with_word(text: &str, letters: &[char]) -> bool {
    let tail: Vec<char> = text.chars().rev().take(letters.len() + 1).collect();
    let n = letters.len();
    !letters.is_empty()
        && tail.len() >= n
        && tail[..n]
            .iter()
            .rev()
            .zip(letters)
            .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
        && tail.get(n).is_none_or(|c| !c.is_alphabetic())
}

/// Where you land on each letter key (hex `AdaptiveTouch`): learned from
/// taps whose meant letter the words around them show, and the personal
/// key centres the decoder reads once they fit your taps better than the
/// drawn ones. Keys never move on screen; the typing core makes no
/// correction with these centres that the drawn ones wouldn't make.
#[derive(Clone, Default)]
pub struct AdaptiveTouch {
    model: Model,
    pending: Option<Span>,
    /// The first tap erased at each place of the word being typed.
    erased: Vec<Option<(f64, f64, char)>>,
    /// The word's length when the first run of erasing began.
    erase_base: Option<usize>,
    /// Each recent label's log-likelihood gain of a context's centres over
    /// the drawn ones, per axis. Memory only.
    gains: Vec<Vec<[f32; 2]>>,
    /// Bumped when the centres the decoder should read change.
    version: u32,
    unsaved: u32,
    cached: Option<(u64, u32, Option<Arc<KeyGrid>>)>,
}

impl AdaptiveTouch {
    /// `grid` with your own centres for `plane`'s letters, or `None` while
    /// this plane has none in use: thin evidence, a new size, or a grip they
    /// don't fit.
    pub fn personal(&mut self, plane: &Plane, grid: &KeyGrid) -> Option<Arc<KeyGrid>> {
        if let Some((key, version, grid)) = &self.cached
            && *key == plane.key
            && *version == self.version
        {
            return grid.clone();
        }
        let c = self
            .model
            .contexts
            .iter()
            .position(|c| c.geometry == plane.key && c.in_use && c.has_snapshot);
        let out = c.map(|c| {
            Arc::new(grid.shifted(|ch| {
                plane
                    .slot(ch)
                    .filter(|&s| !plane.duplicated[s])
                    .map_or((0.0, 0.0), |s| {
                        let (dx, dy) = self.model.offset(c, s);
                        (
                            f64::from(dx) * plane.sizes[s].0,
                            f64::from(dy) * plane.sizes[s].1,
                        )
                    })
            }))
        });
        self.cached = Some((plane.key, self.version, out.clone()));
        out
    }

    /// For the personal dataset: whether `plane` reads your own centres
    /// now, its labelled taps and the most fields one grip learned from.
    pub fn summary(&self, plane: &Plane) -> (bool, u32, u32) {
        let mine = self
            .model
            .contexts
            .iter()
            .filter(|c| c.geometry == plane.key);
        mine.fold((false, 0, 0), |(u, a, f), c| {
            (
                u || (c.in_use && c.has_snapshot),
                a + c.accepted,
                f.max(u32::from(c.sessions)),
            )
        })
    }

    /// A new field: the words in hand go, and a new session counts.
    pub fn begin_session(&mut self) {
        self.forget();
        self.model.session += 1;
    }

    /// Something the words can't follow: the words in hand go.
    pub fn forget(&mut self) {
        self.pending = None;
        self.erased.clear();
        self.erase_base = None;
    }

    /// Delete removed the letter at `index` of the word being typed, which
    /// was tapped at `at` (`None`: typed without a tap).
    pub fn erased(&mut self, index: usize, letter: char, at: Option<(f64, f64)>) {
        self.erase_base.get_or_insert(index + 1);
        if self.erased.len() <= index {
            self.erased.resize(index + 1, None);
        }
        if let (None, Some((x, y))) = (self.erased[index], at) {
            self.erased[index] = Some((x, y, letter));
        }
    }

    /// The correction just made was undone: what was typed stands, and
    /// teaches as a word kept over a fix once the next word shows it stood.
    pub fn undone(&mut self) {
        match &mut self.pending {
            Some(s) if s.outcome == Outcome::Corrected => {
                s.outcome = Outcome::Kept;
                s.labels = s.taps.iter().map(|t| t.letter).collect();
            }
            _ => self.forget(),
        }
    }

    /// The word being typed ended: `token` as typed, one tap per letter
    /// (negative: no tap), how it ended, and `before`, the text before it.
    /// The word before it teaches now if `before` still ends with it; this
    /// one waits for the next. True when the table should be saved.
    pub fn finish(
        &mut self,
        plane: &Plane,
        token: &str,
        taps: &[(i32, i32)],
        end: End,
        before: &str,
    ) -> bool {
        let previous = before.trim_end_matches(|c: char| !c.is_alphabetic());
        let revised = matches!(end, End::Corrected { revised: true });
        let stood = self
            .pending
            .take()
            .filter(|p| !revised && ends_with_word(previous, &p.labels));
        self.pending = self.span(plane, token, taps, end);
        self.erased.clear();
        self.erase_base = None;
        if let Some(span) = stood {
            self.teach(plane, &span);
        }
        self.unsaved >= SAVE_EVERY
    }

    fn span(&self, plane: &Plane, token: &str, taps: &[(i32, i32)], end: End) -> Option<Span> {
        let letters: Vec<char> = token.chars().flat_map(char::to_lowercase).collect();
        if letters.len() > WORD_LIMIT || taps.len() != letters.len() {
            return None;
        }
        // A letter without a tap (a held accent) and the word teaches nothing.
        let taps: Vec<Tap> = letters
            .iter()
            .zip(taps)
            .enumerate()
            .map(|(i, (&letter, &(x, y)))| {
                (x >= 0 && y >= 0).then(|| Tap {
                    x: f64::from(x),
                    y: f64::from(y),
                    letter,
                    erased: self.erased.get(i).copied().flatten(),
                })
            })
            .collect::<Option<_>>()?;
        let (outcome, labels) = match end {
            End::Typed { known: true } => (Outcome::Typed, letters.clone()),
            End::Typed { known: false } => (Outcome::Unknown, letters.clone()),
            End::Corrected { .. } => (Outcome::Corrected, Vec::new()),
            End::Picked {
                text,
                over_correction,
            } => {
                let picked: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
                if picked == letters {
                    let o = if over_correction {
                        Outcome::Kept
                    } else {
                        Outcome::Typed
                    };
                    (o, letters.clone())
                } else if picked.len() == letters.len()
                    && picked.iter().all(|c| c.is_alphabetic())
                    && picked.iter().zip(&letters).filter(|(a, b)| a != b).count()
                        <= CHANGED_LETTER_LIMIT
                {
                    (Outcome::Picked, picked)
                } else {
                    return None;
                }
            }
        };
        let changes = taps
            .iter()
            .filter(|t| t.erased.is_some_and(|e| e.2 != t.letter))
            .count();
        Some(Span {
            retyped: self.erase_base == Some(taps.len()) && changes <= CHANGED_LETTER_LIMIT,
            taps,
            labels,
            outcome,
            geometry: plane.key,
        })
    }

    // A word that stood: each tap with evidence of the letter it meant.
    fn teach(&mut self, plane: &Plane, span: &Span) {
        if span.geometry != plane.key || span.outcome == Outcome::Corrected {
            return;
        }
        let mut weak = 0;
        for (tap, &label) in span.taps.iter().zip(&span.labels) {
            let Some(slot) = plane.slot(label) else {
                continue;
            };
            // The erased tap meant the letter that replaced it: a neighbour, not a miss.
            if let Some((x, y, letter)) = tap.erased
                && span.retyped
                && letter != tap.letter
                && plane.slot_at(x, y) != Some(slot)
                && plane.pitches(x, y, slot) <= NEIGHBOUR_PITCHES
            {
                self.admit(plane, slot, x, y, STRONG);
            }
            let quality = match span.outcome {
                // Only what the key under the finger typed.
                Outcome::Typed
                    if plane.slot_at(tap.x, tap.y) == Some(slot) && weak < WEAK_PER_WORD =>
                {
                    weak += 1;
                    WEAK
                }
                Outcome::Kept => STRONG,
                Outcome::Picked => PICKED,
                _ => continue,
            };
            self.admit(plane, slot, tap.x, tap.y, quality);
        }
    }

    /// One tap with evidence of the letter it meant: the fit check, the
    /// sums, and a promotion every [`PROMOTE_EVERY`] taps.
    fn admit(&mut self, plane: &Plane, slot: usize, x: f64, y: f64, quality: f32) {
        let ((w, h), (cx, cy)) = (plane.sizes[slot], plane.centres[slot]);
        let (ox, oy) = ((x - cx) / w, (y - cy) / h);
        let distance = plane.pitches(x, y, slot);
        if !ox.is_finite() || !oy.is_finite() || distance > MISS_PITCHES {
            return;
        }
        let shrink = (HUBER_PITCHES / distance.max(1e-4)).min(1.0) as f32;
        // How each grip's centres on this plane fit the tap, before it teaches.
        let (sx, sy) = ((plane.spread.0 / w) as f32, (plane.spread.1 / h) as f32);
        let (rx, ry) = (ox as f32 * shrink, oy as f32 * shrink);
        for c in 0..CONTEXTS {
            let context = self.model.contexts[c];
            if context.geometry == plane.key && context.has_snapshot {
                let (dx, dy) = self.model.offset(c, slot);
                let gain = |r: f32, d: f32, s: f32| (r * d - 0.5 * d * d) / (s * s);
                self.push_gain(c, [gain(rx, dx, sx), gain(ry, dy, sy)]);
            }
        }
        let c = self.learning_context(plane.key);
        let session = self.model.session;
        let context = &mut self.model.contexts[c];
        if context.session_stamp != session {
            context.session_stamp = session;
            context.sessions = context.sessions.saturating_add(1);
        }
        self.model
            .add(c, slot, ox as f32, oy as f32, quality * shrink);
        let context = self.model.contexts[c];
        if context.accepted >= CANDIDATE_TAPS && context.since_promotion >= PROMOTE_EVERY {
            self.model.promote(c, &plane.rows);
            if context.in_use {
                self.version += 1;
            }
        }
        self.unsaved += 1;
        self.decide_regime(plane.key);
    }

    // The grip of `geometry` labels go to, making its first one.
    fn learning_context(&mut self, geometry: u64) -> usize {
        let m = &mut self.model;
        if let Some(c) = m
            .contexts
            .iter()
            .position(|c| c.geometry == geometry && c.learning)
        {
            m.clock += 1;
            m.contexts[c].last_used = m.clock;
            return c;
        }
        let c = m.ensure_context(geometry, 0);
        m.contexts[c].learning = true;
        self.reset_gains(c);
        c
    }

    // Falls back to the drawn centres when the grip in use fits recent taps
    // worse than they do; lets labels teach the other grip when the learning
    // one, which had the evidence to be used, stopped fitting; takes a grip
    // into use once it has the evidence and fits.
    fn decide_regime(&mut self, geometry: u64) {
        let on = |m: &Model| -> Vec<usize> {
            (0..CONTEXTS)
                .filter(|&c| m.contexts[c].geometry == geometry)
                .collect()
        };
        let regimes = on(&self.model);
        let mut changed = false;
        for &c in &regimes {
            if self.model.contexts[c].in_use
                && self.count(c) >= MONITOR_MINIMUM
                && self.misfits(c, DISENGAGE_AXIS, DISENGAGE_GAIN)
            {
                self.model.contexts[c].in_use = false;
                changed = true;
            }
        }
        if let Some(&learning) = regimes.iter().find(|&&c| self.model.contexts[c].learning)
            && self.model.contexts[learning].active_eligible()
            && self.count(learning) >= MONITOR_MINIMUM + 8
            && self.misfits(learning, SWITCH_AXIS, SWITCH_GAIN)
            && self.recent_gain(learning) < 0.0
        {
            let regime = u8::from(self.model.contexts[learning].regime == 0);
            let next = match self.model.context(geometry, regime) {
                // The other grip fits the newest taps: it is back. One that
                // doesn't is a third grip's to learn afresh.
                Some(other) => {
                    if self.model.contexts[other].has_snapshot
                        && !(self.count(other) > 0 && self.recent_gain(other) > 0.0)
                    {
                        self.model.clear(other);
                        let o = &mut self.model.contexts[other];
                        (o.geometry, o.regime) = (geometry, regime);
                        self.reset_gains(other);
                    }
                    other
                }
                None => {
                    let c = self.model.ensure_context(geometry, regime);
                    self.reset_gains(c);
                    c
                }
            };
            self.model.contexts[learning].learning = false;
            self.model.contexts[next].learning = true;
        }
        let now = on(&self.model);
        if now.iter().all(|&c| !self.model.contexts[c].in_use) {
            let ready = now
                .iter()
                .copied()
                .filter(|&c| {
                    let [x, y] = self.mean_gain(c);
                    self.model.contexts[c].active_eligible()
                        && self.count(c) >= MONITOR_MINIMUM
                        && x + y > 0.0
                        && x.min(y) > ENGAGE_AXIS
                        && self.recent_gain(c) > 0.0
                })
                .max_by(|&a, &b| {
                    let s = |c| self.mean_gain(c).iter().sum::<f32>();
                    s(a).total_cmp(&s(b))
                });
            if let Some(best) = ready {
                self.model.contexts[best].in_use = true;
                for c in now {
                    self.model.contexts[c].learning = c == best;
                }
                changed = true;
            }
        }
        if changed {
            self.version += 1;
        }
    }

    fn window(&mut self, c: usize) -> &mut Vec<[f32; 2]> {
        if self.gains.len() < CONTEXTS {
            self.gains.resize(CONTEXTS, Vec::new());
        }
        &mut self.gains[c]
    }

    fn push_gain(&mut self, c: usize, g: [f32; 2]) {
        let w = self.window(c);
        if w.len() == WINDOW {
            w.remove(0);
        }
        w.push(g);
    }

    fn reset_gains(&mut self, c: usize) {
        self.window(c).clear();
    }

    fn count(&self, c: usize) -> usize {
        self.gains.get(c).map_or(0, Vec::len)
    }

    fn mean_gain(&self, c: usize) -> [f32; 2] {
        let Some(w) = self.gains.get(c).filter(|w| !w.is_empty()) else {
            return [0.0; 2];
        };
        let n = w.len() as f32;
        [
            w.iter().map(|g| g[0]).sum::<f32>() / n,
            w.iter().map(|g| g[1]).sum::<f32>() / n,
        ]
    }

    // The grip fits worse than the drawn centres along one axis, or overall.
    fn misfits(&self, c: usize, axis: f32, total: f32) -> bool {
        let [x, y] = self.mean_gain(c);
        x.min(y) < axis || x + y < total
    }

    // The newest quarter of the window, both axes: a later window that must agree.
    fn recent_gain(&self, c: usize) -> f32 {
        let Some(w) = self.gains.get(c).filter(|w| !w.is_empty()) else {
            return 0.0;
        };
        let recent = &w[w.len() - w.len().min(WINDOW / 4)..];
        recent.iter().map(|g| g[0] + g[1]).sum::<f32>() / recent.len() as f32
    }

    /// Whether a plane reads your own centres now (for tests and settings).
    pub fn in_use(&self) -> bool {
        self.model.contexts.iter().any(|c| c.in_use)
    }
}

/// Corrections you undid (hex's rejected fixes): pairs of what was typed
/// and what it became, hashed; undone twice, the fix is no longer made (it
/// is still offered in the strip).
#[derive(Clone, Debug, Default)]
pub struct Rejections {
    /// (pair, times undone), oldest first.
    pairs: Vec<(u64, u8)>,
}

fn pair(original: &str, replacement: &str) -> u64 {
    let key = format!(
        "{}\0{}",
        lookup(&original.to_lowercase()),
        lookup(&replacement.to_lowercase())
    );
    fnv(key.as_bytes())
}

impl Rejections {
    pub fn undone(&mut self, original: &str, replacement: &str) {
        let key = pair(original, replacement);
        let count = match self.pairs.iter().position(|p| p.0 == key) {
            Some(i) => self.pairs.remove(i).1,
            None => 0,
        };
        self.pairs.push((key, (count + 1).min(2)));
        if self.pairs.len() > PAIRS {
            self.pairs.remove(0);
        }
    }

    pub fn blocks(&self, original: &str, replacement: &str) -> bool {
        let key = pair(original, replacement);
        self.pairs.iter().any(|p| p.0 == key && p.1 >= 2)
    }
}

/// Hex FastTaps.kt (f6c628d5, MIT). Keep only the speed of each tap
/// in this word. 350 ms or slower is 0, 110 ms or faster is 240.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FastTaps {
    speeds: [u8; super::MAX_LENGTH],
    gain: f32,
}

impl FastTaps {
    pub(crate) fn set(&mut self, i: usize, gap: Option<u64>, gain: f32) {
        if let Some(slot) = self.speeds.get_mut(i) {
            *slot = 350_u64.saturating_sub(gap.unwrap_or(350)).min(240) as u8;
            if gap.is_some() {
                self.gain = gain;
            }
        }
    }

    pub(crate) fn spread(&self, i: usize) -> f64 {
        1.0 + f64::from(self.gain) * f64::from(self.speeds[i]) / 240.0
    }

    pub(crate) fn mean(&self, n: usize) -> f32 {
        if n == 0 || n > self.speeds.len() {
            return 0.0;
        }
        self.speeds[..n].iter().copied().map(f32::from).sum::<f32>() / (240 * n) as f32
    }
}

/// Everything learned from typing, as one table in the app's no-backup
/// storage (`typing-learning`), never in a backup, export or log. One per
/// process ([`shared`]), used on the main thread; a session starts with its
/// own until the host gives it this one.
#[derive(Clone, Default)]
pub struct Learning {
    pub touch: AdaptiveTouch,
    pub rejections: Rejections,
    fast_gain: Option<f32>,
    path: Option<PathBuf>,
}

const MAGIC: &[u8; 4] = b"HYL1";
const FILE: &str = "typing-learning";
/// Writes issued, and the newest written (an older one never overwrites it).
static ISSUED: AtomicU64 = AtomicU64::new(0);
static WRITTEN: Mutex<u64> = Mutex::new(0);

/// The process's learning, shared by the keyboard and the settings screen.
pub fn shared() -> &'static Arc<Mutex<Learning>> {
    static S: OnceLock<Arc<Mutex<Learning>>> = OnceLock::new();
    S.get_or_init(Arc::default)
}

impl Learning {
    pub(crate) fn gain(&self) -> f32 {
        self.fast_gain.unwrap_or(0.2)
    }

    /// A picked correction widens the spread, a reverted one tightens it.
    /// Case, accents, punctuation and completions say nothing about aim.
    pub(crate) fn tune(&mut self, typed: &str, replacement: &str, speed: f32) -> bool {
        if speed == 0.0 {
            return false;
        }
        let letters = |s: &str| {
            s.to_lowercase()
                .nfd()
                .filter(|c| c.is_alphabetic())
                .collect::<String>()
        };
        let (a, b) = (letters(typed), letters(replacement));
        let gain = (self.gain() + speed * 0.04).clamp(0.0, 0.8);
        if b.is_empty() || b.starts_with(&a) || gain == self.gain() {
            return false;
        }
        self.fast_gain = Some(gain);
        true
    }

    /// Reads what is kept in `dir` and keeps it there from now on. A damaged
    /// table, or one of another version, is dropped rather than half read.
    pub fn open(&mut self, dir: &Path) {
        let path = dir.join(FILE);
        if let Some(l) = std::fs::read(&path)
            .ok()
            .and_then(|b| Learning::from_bytes(&b))
        {
            *self = l;
        }
        self.path = Some(path);
    }

    /// Everything learned goes, from memory and from the phone, at once.
    /// Whether nothing is left on the phone.
    pub fn clear(&mut self) -> bool {
        let path = self.path.take();
        *self = Learning {
            path: path.clone(),
            ..Learning::default()
        };
        let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        *written = ISSUED.fetch_add(1, Ordering::SeqCst) + 1;
        path.is_none_or(|p| match std::fs::remove_file(p) {
            Ok(()) => true,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        })
    }

    /// Keeps what adaptive touch learned since it was last kept.
    pub fn save_changed(&mut self) {
        if std::mem::take(&mut self.touch.unsaved) > 0 {
            self.save();
        }
    }

    /// Keeps the table on the phone, off this thread.
    pub fn save(&self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let bytes = self.to_bytes();
        let issued = ISSUED.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
            if issued > *written {
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                    *written = issued;
                }
            }
        });
    }

    fn to_bytes(&self) -> Vec<u8> {
        let m = &self.touch.model;
        let mut b = Vec::with_capacity(24_000);
        b.extend_from_slice(MAGIC);
        for v in [m.clock, m.session] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for c in &m.contexts {
            b.extend_from_slice(&c.geometry.to_le_bytes());
            let flags =
                u8::from(c.has_snapshot) | u8::from(c.in_use) << 1 | u8::from(c.learning) << 2;
            b.extend_from_slice(&[c.regime, flags, c.bin]);
            for v in [c.bin_fill, c.sessions] {
                b.extend_from_slice(&v.to_le_bytes());
            }
            for v in [c.last_used, c.accepted, c.session_stamp, c.since_promotion] {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in m.stats.iter().chain(&m.snapshot) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&(self.rejections.pairs.len() as u32).to_le_bytes());
        for &(k, n) in &self.rejections.pairs {
            b.extend_from_slice(&k.to_le_bytes());
            b.push(n);
        }
        if let Some(gain) = self.fast_gain {
            b.extend_from_slice(&gain.to_le_bytes());
        }
        let sum = fnv(&b);
        b.extend_from_slice(&sum.to_le_bytes());
        b
    }

    fn from_bytes(bytes: &[u8]) -> Option<Learning> {
        let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(8)?)?;
        if fnv(body).to_le_bytes() != sum || !body.starts_with(MAGIC) {
            return None;
        }
        let mut r = Reader(&body[4..]);
        let mut m = Model {
            clock: r.u32()?,
            session: r.u32()?,
            ..Model::default()
        };
        for c in &mut m.contexts {
            c.geometry = r.u64()?;
            let [regime, flags, bin] = r.take::<3>()?;
            (c.regime, c.bin) = (regime, bin.min(BINS as u8 - 1));
            (c.has_snapshot, c.in_use, c.learning) =
                (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
            c.bin_fill = u16::from_le_bytes(r.take()?);
            c.sessions = u16::from_le_bytes(r.take()?);
            c.last_used = r.u32()?;
            c.accepted = r.u32()?;
            c.session_stamp = r.u32()?;
            c.since_promotion = r.u32()?;
        }
        for v in m.stats.iter_mut().chain(m.snapshot.iter_mut()) {
            *v = f32::from_le_bytes(r.take()?);
            if !v.is_finite() {
                return None;
            }
        }
        if m.snapshot.iter().any(|v| v.abs() > BOUND) {
            return None;
        }
        let mut rejections = Rejections::default();
        for _ in 0..r.u32()?.min(PAIRS as u32) {
            let k = r.u64()?;
            let [n] = r.take::<1>()?;
            rejections.pairs.push((k, n.min(2)));
        }
        // Build 89 and earlier ended after the rejected pairs.
        let fast_gain = if r.0.is_empty() {
            None
        } else {
            let gain = f32::from_le_bytes(r.take()?);
            if !(0.0..=0.8).contains(&gain) {
                return None;
            }
            Some(gain)
        };
        r.0.is_empty().then(|| Learning {
            touch: AdaptiveTouch {
                model: m,
                ..AdaptiveTouch::default()
            },
            rejections,
            fast_gain,
            path: None,
        })
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_at_checked(N)?;
        self.0 = rest;
        head.try_into().ok()
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    const WORDS: [&str; 6] = ["the", "quick", "brown", "fox", "jumps", "lazy"];

    /// Keys 90 × 140 px every 100 × 150, as the typing core reads them.
    fn plane() -> (Plane, KeyGrid) {
        let mut keys = Vec::new();
        for (r, row) in ROWS.iter().enumerate() {
            for (i, c) in row.chars().enumerate() {
                let x = i as i32 * 100 + r as i32 * 50;
                keys.push(Key {
                    code: c as i32,
                    x,
                    y: r as i32 * 150,
                    w: 90,
                    h: 140,
                });
            }
        }
        let grid = KeyGrid::from_keys(&keys).unwrap();
        (Plane::new(&keys, &grid, &[]).unwrap(), grid)
    }

    /// Types `n` words in one field, each tapped `offset` keycaps off its
    /// keys and left as typed.
    fn type_words(t: &mut AdaptiveTouch, p: &Plane, n: usize, offset: (f64, f64)) {
        let mut before = String::new();
        for k in 0..n {
            let word = WORDS[k % WORDS.len()];
            let taps: Vec<(i32, i32)> = word
                .chars()
                .map(|c| {
                    let s = p.slot(c).unwrap();
                    let ((cx, cy), (w, h)) = (p.centres[s], p.sizes[s]);
                    ((cx + offset.0 * w) as i32, (cy + offset.1 * h) as i32)
                })
                .collect();
            t.finish(p, word, &taps, End::Typed { known: true }, &before);
            before = format!("{before}{word} ");
        }
    }

    fn largest_offset(t: &AdaptiveTouch) -> f32 {
        t.model.snapshot.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    fn accepted(t: &AdaptiveTouch) -> u32 {
        t.model.contexts.iter().map(|c| c.accepted).sum()
    }

    #[test]
    fn your_own_centres_take_over_only_after_400_taps_over_3_fields() {
        let (p, grid) = plane();
        let mut t = AdaptiveTouch::default();
        t.begin_session();
        type_words(&mut t, &p, 300, (0.25, 0.1));
        assert!(
            accepted(&t) >= ACTIVE_TAPS && !t.in_use(),
            "one field is not enough"
        );
        assert!(t.personal(&p, &grid).is_none());
        for _ in 0..2 {
            t.begin_session();
            type_words(&mut t, &p, 10, (0.25, 0.1));
        }
        assert!(t.in_use());
        let own = t.personal(&p, &grid).unwrap();
        let (drawn, moved) = (grid.centre('t').unwrap(), own.centre('t').unwrap());
        assert!(moved.x > drawn.x && moved.x - drawn.x <= f64::from(BOUND) * 90.0 + 1e-6);
    }

    #[test]
    fn offsets_move_at_most_a_step_and_stay_within_the_bound() {
        let (p, _) = plane();
        let mut t = AdaptiveTouch::default();
        let mut last = 0.0;
        for _ in 0..60 {
            t.begin_session();
            type_words(&mut t, &p, 4, (0.4, 0.3));
            let now = largest_offset(&t);
            // Four words make at most one promotion.
            assert!(now - last <= STEP + 1e-6, "{last} -> {now}");
            last = now;
        }
        assert!((last - BOUND).abs() < 1e-6, "{last}");
    }

    #[test]
    fn another_grip_falls_back_to_the_drawn_centres_within_three_sentences() {
        let (p, grid) = plane();
        let mut t = AdaptiveTouch::default();
        for _ in 0..4 {
            t.begin_session();
            type_words(&mut t, &p, 60, (0.25, 0.0));
        }
        assert!(t.personal(&p, &grid).is_some());
        t.begin_session();
        let mut words = 0;
        while t.personal(&p, &grid).is_some() {
            type_words(&mut t, &p, 2, (-0.25, 0.0));
            words += 2;
            assert!(words <= 30, "still in use after {words} words");
        }
    }

    #[test]
    fn only_a_word_that_stood_teaches_and_an_undone_fix_teaches_as_kept() {
        let (p, _) = plane();
        let mut t = AdaptiveTouch::default();
        let taps = [(45, 70), (145, 70), (245, 70)];
        let mut before = String::from("something else ");
        let next = |t: &mut AdaptiveTouch, end: End, before: &mut String| {
            t.finish(&p, "qwe", &taps, end, before);
            before.push_str("qwe ");
            accepted(t)
        };
        t.finish(&p, "qwe", &taps, End::Typed { known: true }, "");
        // The text before the next word no longer ends with it.
        assert_eq!(next(&mut t, End::Typed { known: true }, &mut before), 0);
        assert_eq!(
            next(&mut t, End::Corrected { revised: false }, &mut before),
            3
        );
        // A correction left in place: a model can't confirm itself.
        assert_eq!(
            next(&mut t, End::Corrected { revised: false }, &mut before),
            3
        );
        t.undone();
        assert_eq!(next(&mut t, End::Typed { known: true }, &mut before), 6);
        assert_eq!(
            t.model.stats[0],
            WEAK + STRONG,
            "q: one word as typed, one kept"
        );
        // A word no dictionary has, left as typed, teaches nothing.
        assert_eq!(next(&mut t, End::Typed { known: false }, &mut before), 9);
        assert_eq!(next(&mut t, End::Typed { known: true }, &mut before), 9);
    }

    #[test]
    fn what_is_learned_survives_a_restart_and_clear_removes_it() {
        let (p, _) = plane();
        let dir = std::env::temp_dir().join(format!("hyvel-learning-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = Learning::default();
        l.open(&dir);
        type_words(&mut l.touch, &p, 200, (0.2, 0.0));
        l.rejections.undone("teh", "the");
        l.rejections.undone("Teh", "the");
        let bytes = l.to_bytes();
        let back = Learning::from_bytes(&bytes).unwrap();
        assert_eq!(back.touch.model.stats, l.touch.model.stats);
        assert_eq!(back.touch.model.snapshot, l.touch.model.snapshot);
        assert!(back.rejections.blocks("teh", "the") && !back.rejections.blocks("teh", "tea"));
        assert_eq!(back.gain(), 0.2);
        assert!(l.tune("tge", "the", 1.0));
        assert_eq!(
            Learning::from_bytes(&l.to_bytes()).unwrap().gain(),
            l.gain()
        );
        assert!(!l.tune("im", "I'm", -1.0));
        assert!(!l.tune("keyb", "keyboard", 1.0));
        let mut damaged = bytes.clone();
        damaged[100] ^= 1;
        assert!(Learning::from_bytes(&damaged).is_none());
        std::fs::write(dir.join(FILE), &bytes).unwrap();
        assert!(l.clear());
        assert!(!dir.join(FILE).exists());
        assert_eq!((largest_offset(&l.touch), accepted(&l.touch)), (0.0, 0));
        assert!(!l.rejections.blocks("teh", "the"));
        assert_eq!(l.gain(), 0.2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
