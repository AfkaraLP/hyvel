//! Typed text offsets and grapheme/word helpers.
//!
//! Android editors address text in UTF-16 code units; Rust strings are UTF-8.
//! Offsets that cross the Java boundary are always [`Utf16`] and are never
//! mixed with byte or `char` indexes.

use unicode_segmentation::UnicodeSegmentation;

/// A count or position in UTF-16 code units, as used by `InputConnection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(transparent)]
pub struct Utf16(pub u32);

impl Utf16 {
    pub fn of(s: &str) -> Utf16 {
        Utf16(s.encode_utf16().count() as u32)
    }

    pub fn saturating_sub(self, other: Utf16) -> Utf16 {
        Utf16(self.0.saturating_sub(other.0))
    }
}

impl std::ops::Add for Utf16 {
    type Output = Utf16;
    fn add(self, rhs: Utf16) -> Utf16 {
        Utf16(self.0 + rhs.0)
    }
}

/// Length of the last grapheme cluster, e.g. a flag emoji is one grapheme but
/// four UTF-16 units.
pub fn last_grapheme(s: &str) -> Option<&str> {
    s.graphemes(true).next_back()
}

/// Remove the last grapheme cluster from `s` in place.
pub fn pop_grapheme(s: &mut String) -> Option<Utf16> {
    let g = last_grapheme(s)?;
    let len = Utf16::of(g);
    let cut = s.len() - g.len();
    s.truncate(cut);
    Some(len)
}

/// Characters that extend a composing word. `_` and digits are included so
/// identifiers such as `snake_case2` compose as one unit.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn is_word_text(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_word_char)
}

/// Letters, digits, `_`, an apostrophe and emoji belong to a word (hex's
/// `DeleteSlide.isWordCharacter`, by grapheme).
pub fn is_word_grapheme(g: &str) -> bool {
    g.chars().any(|c| {
        is_word_char(c)
            || matches!(c, '\'' | '’')
            || (c >= '\u{2190}' && !('\u{3000}'..='\u{303F}').contains(&c))
    })
}

/// What Option-Delete takes, back from the end of `before` (hex's
/// `DeleteSlide.wordLengths`, MIT): each word with the spaces and
/// punctuation after it. The distance in bytes from the end to each word's
/// start, nearest first.
pub fn word_starts(before: &str) -> Vec<usize> {
    word_offsets(before).collect()
}

pub(crate) fn word_offsets(before: &str) -> impl Iterator<Item = usize> {
    let mut len = 0;
    let mut gs = before.graphemes(true).rev().peekable();
    std::iter::from_fn(move || {
        gs.peek()?;
        while let Some(g) = gs.next_if(|g| !is_word_grapheme(g)) {
            len += g.len();
        }
        while let Some(g) = gs.next_if(|g| is_word_grapheme(g)) {
            len += g.len();
        }
        Some(len)
    })
}

/// The word surrounding the cursor, as UTF-16 lengths to the left and right.
/// Returns `None` when the cursor is not touching a word.
pub fn word_around(before: &str, after: &str) -> Option<(Utf16, Utf16)> {
    let left = before
        .split_word_bounds()
        .next_back()
        .filter(|w| w.chars().any(is_word_char))
        .map(Utf16::of)
        .unwrap_or_default();
    let right = after
        .split_word_bounds()
        .next()
        .filter(|w| w.chars().any(is_word_char))
        .map(Utf16::of)
        .unwrap_or_default();
    if left.0 == 0 && right.0 == 0 {
        None
    } else {
        Some((left, right))
    }
}
