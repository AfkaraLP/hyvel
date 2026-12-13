//! Typing core ported from hex's Android keyboard (<https://github.com/anomalyco/hex>
//! at b174c41f, MIT, Copyright (c) 2026 Christopher Langton and the hex
//! authors; `licenses/hex-MIT.txt`), made bilingual. The session's
//! suggestion worker reads each word with it ([`query`]).
//!
//! - [`model`]: HXTM v3 models and their sidecars (`TypingModel.kt`,
//!   `Capitals.kt`, `NeverSuggest.kt`).
//! - [`decoder`]: the touch Gaussian, beam search, margins, missed-space
//!   splits and joins (`SpatialDecoder.kt`).
//! - [`word`]: the word being typed and the one a space just finished:
//!   corrections, retroactive revisions and joins, the strip, next words
//!   (`TypingWord.kt`, `ContextWords.kt`, `EnglishFixes.kt`).
//! - [`query`]: one suggestion request of Hyvel's session, read on the
//!   worker.
//! - [`adaptive`]: what typing teaches: your own key centres and the
//!   corrections you undo (`AdaptiveTouch*.kt`).
//!
//! Bilingual: hex reads one language. Here every word is read against each
//! loaded model at once. Each language has a weight (from Hyvel's language
//! evidence, [`weights_for`]); its penalty is `ln(max weight / weight)`
//! nats, added to every word's language-model cost in that language before
//! hex's language-model weight (1.5 English, 1.25 others) multiplies it. The
//! likeliest language pays nothing, so a single language decodes exactly as
//! hex does, and a language of weight 0 takes no part.

pub mod adaptive;
pub mod decoder;
mod english;
pub mod model;
pub mod query;
pub mod swipe;
mod user;
pub mod word;

use std::sync::Arc;

pub use decoder::{Decision, KeyGrid, KeyPoint, KeyRect, Reading};
pub use model::{ModelFiles, TypingModel};
pub use user::UserWords;
pub use word::{Correction, Kind, Suggestion, TypingWord};

use crate::predict::LangMode;

/// Whether a period after `word` ends an abbreviation ("etc", "e.g"),
/// which a period never corrects.
pub fn is_abbreviation(word: &str) -> bool {
    english::is_abbreviation(&word.to_lowercase())
}

/// Longest word the decoder reads.
pub const MAX_LENGTH: usize = 32;

/// A key as the typing core reads taps against it: the character it types
/// (lowercase; 32 for the space bar, negative for other keys) and its
/// rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: i32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The coordinate of a letter typed without a tap.
pub const NOT_A_COORDINATE: i32 = -1;

/// Bits of evidence at full confidence in automatic mode, as the current
/// predictor's `weights::LANG_BIAS`.
const AUTO_BIAS_BITS: f64 = 2.0;

/// The weight of each language for `mode`: fixed in English or Swedish
/// mode (the other language takes no part), and in automatic mode from
/// `sv_bias` (−1 English … +1 Swedish): the disfavoured language loses up
/// to two bits.
pub fn weights_for(mode: LangMode, sv_bias: f32) -> Vec<(&'static str, f64)> {
    match mode {
        LangMode::En => vec![("en", 1.0), ("sv", 0.0)],
        LangMode::Sv => vec![("en", 0.0), ("sv", 1.0)],
        LangMode::Auto => {
            let b = f64::from(sv_bias.clamp(-1.0, 1.0));
            let k = AUTO_BIAS_BITS * std::f64::consts::LN_2;
            vec![
                ("en", (-k * b.max(0.0)).exp()),
                ("sv", (-k * (-b).max(0.0)).exp()),
            ]
        }
    }
}

/// The languages Hyvel ships, in load order. English is required; a
/// language whose model isn't in the directory yet is left out.
pub const LANGUAGES: [&str; 2] = ["en", "sv"];

/// Loads every shipped language found in `dir` (the verified copy of
/// `assets/typing`). English must load; another language is skipped when
/// its model file is absent and is an error when present but unreadable.
pub fn load_dir(dir: &std::path::Path) -> Result<Languages, String> {
    let mut models = Vec::new();
    for lang in LANGUAGES {
        if lang != "en" && !dir.join(format!("{lang}.hextm")).is_file() {
            continue;
        }
        let files = ModelFiles::read_dir(dir, lang)?;
        models.push(Arc::new(TypingModel::new(lang, files)?));
    }
    Ok(Languages::new(models))
}

/// One loaded language and its current weight.
#[derive(Clone)]
pub struct Language {
    pub model: Arc<TypingModel>,
    weight: f64,
    penalty: f64,
}

/// The loaded languages with their weights.
#[derive(Clone, Default)]
pub struct Languages {
    list: Vec<Language>,
}

impl Languages {
    /// `models`, each with weight 1 until [`Languages::weigh`].
    pub fn new(models: impl IntoIterator<Item = Arc<TypingModel>>) -> Languages {
        let mut l = Languages {
            list: models
                .into_iter()
                .map(|model| Language {
                    model,
                    weight: 1.0,
                    penalty: 0.0,
                })
                .collect(),
        };
        l.update_penalties();
        l
    }

    /// Sets the weight of each named language; languages not named keep
    /// theirs. Weights need not sum to one; only their ratios count.
    pub fn weigh(&mut self, weights: &[(&str, f64)]) {
        for l in &mut self.list {
            if let Some((_, w)) = weights.iter().find(|(name, _)| *name == l.model.language()) {
                l.weight = w.max(0.0);
            }
        }
        self.update_penalties();
    }

    fn update_penalties(&mut self) {
        let max = self.list.iter().map(|l| l.weight).fold(0.0, f64::max);
        for l in &mut self.list {
            l.penalty = if l.weight > 0.0 && max > 0.0 {
                (max / l.weight).ln()
            } else {
                f64::INFINITY
            };
        }
    }

    /// The loaded languages' names, in load order.
    pub fn names(&self) -> Vec<&str> {
        self.list.iter().map(|l| l.model.language()).collect()
    }

    /// Every loaded model, in load order, whatever its weight.
    pub fn models(&self) -> impl Iterator<Item = &TypingModel> {
        self.list.iter().map(|l| &*l.model)
    }

    /// The languages taking part, likeliest first, with their position in
    /// load order and penalty.
    pub(crate) fn active(&self) -> impl Iterator<Item = (usize, &TypingModel, f64)> {
        let mut order: Vec<usize> = (0..self.list.len())
            .filter(|&i| self.list[i].penalty.is_finite())
            .collect();
        order.sort_by(|&a, &b| self.list[a].penalty.total_cmp(&self.list[b].penalty));
        order
            .into_iter()
            .map(|i| (i, &*self.list[i].model, self.list[i].penalty))
    }
}

#[cfg(test)]
mod tests;
