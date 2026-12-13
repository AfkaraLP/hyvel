//! HXTM v3 typing models and their sidecars (`.valid`, `.capitals`,
//! `.spellings`, `never-suggest.tsv`).
//!
//! Ported from hex (<https://github.com/anomalyco/hex>, b174c41f,
//! `android/app/src/main/java/ly/anoma/hex/typing/TypingModel.kt`,
//! `Capitals.kt`, `NeverSuggest.kt`), MIT, Copyright (c) 2026 Christopher
//! Langton and the hex authors. See `licenses/hex-MIT.txt`.
//!
//! Format v3 (little-endian), from hex's `build-typing-model.py`:
//!
//! ```text
//! "HXTM" u32 version=3, u32 words N, u32 pairs B, u32 blob bytes, u32 alphabet size A,
//! char[4] language
//! A x (u32 Unicode scalar, u8 code, u8 base code, u16 0)   codes 1..A by scalar; base is
//!     the unaccented letter's code (é -> e) or the letter's own
//! u32[N+1] word offsets into the blob (words sorted by code bytes), u8[N] word cost,
//! padding to 4, u32[N+1] first pair of each word, u32[B] second words (sorted within
//! each first word), u8[B] pair cost, blob (one code byte per letter)
//! Costs are -ln(p) in eighths of a nat, clamped to 255: P(word), and P(second | first).
//! ```
//!
//! hex maps the file; Hyvel owns the bytes (no `unsafe`) and checks every
//! offset once at load, so a corrupt file is refused instead of read out of
//! bounds.

use std::collections::HashMap;
use std::path::Path;

/// A word list sorted by letter codes, searched letter by letter: the
/// model's, or the user's own (hex `Lexicon`).
pub(crate) trait Lexicon {
    fn size(&self) -> usize;
    fn length(&self, word: usize) -> usize;
    /// The words in `[lo, hi)`, which share their first `depth` letters,
    /// whose next letter is `code`; `None` when there are none.
    fn child(&self, lo: usize, hi: usize, depth: usize, code: usize) -> Option<(usize, usize)>;
}

const MAGIC: u32 = 0x4d54_5848; // "HXTM"
const UNCOUNTED: i32 = 256;

/// One language's HXTM v3 model with its sidecars.
pub struct TypingModel {
    data: Box<[u8]>,
    language: String,
    words: usize,
    alphabet: usize,
    chars: Vec<char>,
    bases: Vec<usize>,
    codes: HashMap<char, usize>,
    starts: usize,
    uni: usize,
    rows: usize,
    seconds: usize,
    bi: usize,
    blob: usize,
    /// hex caches the first three levels of the sorted list's boundaries
    /// lazily; here they are computed at load (immutable, shared by threads).
    shallow: HashMap<(usize, usize), Box<[u32]>>,
    valid: Option<Box<[u8]>>,
    capitals: Option<Sidecar>,
    spellings: Option<Sidecar>,
    pub(crate) never: NeverSuggest,
}

/// The bytes of one language's model files, as shipped in
/// `android/app/src/main/assets/typing/`.
pub struct ModelFiles {
    pub model: Vec<u8>,
    pub valid: Option<Vec<u8>>,
    pub capitals: Option<Vec<u8>>,
    pub spellings: Option<Vec<u8>>,
    /// `never-suggest.tsv`, shared by every language.
    pub never_suggest: String,
}

impl ModelFiles {
    /// `<dir>/<language>.hextm` with its sidecars beside it and
    /// `<dir>/never-suggest.tsv` (hex `TypingModel.file`).
    pub fn read_dir(dir: &Path, language: &str) -> Result<ModelFiles, String> {
        let read =
            |name: String| std::fs::read(dir.join(&name)).map_err(|e| format!("{name}: {e}"));
        let optional = |name: String| {
            let p = dir.join(name);
            p.is_file().then(|| std::fs::read(&p).ok()).flatten()
        };
        Ok(ModelFiles {
            model: read(format!("{language}.hextm"))?,
            valid: optional(format!("{language}.valid")),
            capitals: optional(format!("{language}.capitals")),
            spellings: optional(format!("{language}.spellings")),
            never_suggest: std::fs::read_to_string(dir.join("never-suggest.tsv"))
                .map_err(|e| format!("never-suggest.tsv: {e}"))?,
        })
    }
}

fn u32_at(data: &[u8], pos: usize) -> Option<u32> {
    data.get(pos..pos + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl TypingModel {
    /// Reads and checks a model (hex `TypingModel.open` and `init`, plus
    /// bounds checks of every offset the reader follows).
    pub fn new(language: &str, files: ModelFiles) -> Result<TypingModel, String> {
        let data = files.model.into_boxed_slice();
        let bad = |what: &str| format!("{language}.hextm: {what}");
        let int = |pos: usize| {
            u32_at(&data, pos)
                .map(|v| v as usize)
                .ok_or_else(|| bad("truncated"))
        };
        if data.len() < 36 || !(1..=250).contains(&int(20)?) {
            return Err(bad("not a typing model"));
        }
        for sidecar in [&files.valid, &files.capitals, &files.spellings]
            .into_iter()
            .flatten()
        {
            if sidecar.last() != Some(&b'\n') {
                return Err(bad("sidecar without a final newline"));
            }
        }
        let (words, pairs, blob_bytes, alphabet) = (int(8)?, int(12)?, int(16)?, int(20)?);
        if int(0)? != MAGIC as usize
            || int(4)? != 3
            || !(1..=250_000).contains(&words)
            || pairs > 2_000_000
            || blob_bytes == 0
        {
            return Err(bad("unsupported header"));
        }
        let starts = 28 + 8 * alphabet;
        let uni = starts + 4 * (words + 1);
        let rows = (uni + words + 3) & !3;
        let seconds = rows + 4 * (words + 1);
        let bi = seconds + 4 * pairs;
        let blob = bi + pairs;
        if blob + blob_bytes != data.len() {
            return Err(bad("sizes do not add up"));
        }
        let lang: String = data[24..28]
            .iter()
            .filter(|&&b| b != 0)
            .map(|&b| b as char)
            .collect();
        if lang != language
            || int(starts)? != 0
            || int(starts + 4 * words)? != blob_bytes
            || int(rows)? != 0
            || int(rows + 4 * words)? != pairs
        {
            return Err(bad("header does not match its tables"));
        }
        let mut chars = vec!['\0'; alphabet + 1];
        let mut bases = vec![0usize; alphabet + 1];
        let mut codes = HashMap::new();
        for i in 0..alphabet {
            let p = 28 + i * 8;
            let code = data[p + 4] as usize;
            let base = data[p + 5] as usize;
            let scalar = int(p)?;
            if !(1..=alphabet).contains(&code)
                || !(1..=alphabet).contains(&base)
                || !(1..=65535).contains(&scalar)
            {
                return Err(bad("bad alphabet entry"));
            }
            let c = char::from_u32(scalar as u32).ok_or_else(|| bad("bad alphabet scalar"))?;
            chars[code] = c;
            codes.insert(c, code);
            bases[code] = base;
        }
        // Every offset the reader follows, once.
        let mut last = 0;
        for w in 0..=words {
            let s = int(starts + 4 * w)?;
            if s < last || s > blob_bytes {
                return Err(bad("word offsets out of order"));
            }
            last = s;
        }
        if data[blob..]
            .iter()
            .any(|&b| b == 0 || b as usize > alphabet)
        {
            return Err(bad("blob holds a letter outside the alphabet"));
        }
        let mut last = 0;
        for w in 0..=words {
            let s = int(rows + 4 * w)?;
            if s < last || s > pairs {
                return Err(bad("pair rows out of order"));
            }
            last = s;
        }
        for p in 0..pairs {
            if int(seconds + 4 * p)? >= words {
                return Err(bad("pair names a word outside the model"));
            }
        }
        let never = NeverSuggest::empty(words);
        let mut model = TypingModel {
            data,
            language: language.to_string(),
            words,
            alphabet,
            chars,
            bases,
            codes,
            starts,
            uni,
            rows,
            seconds,
            bi,
            blob,
            shallow: HashMap::new(),
            valid: files.valid.map(Vec::into_boxed_slice),
            capitals: files.capitals.map(|d| Sidecar(d.into_boxed_slice())),
            spellings: files.spellings.map(|d| Sidecar(d.into_boxed_slice())),
            never,
        };
        model.shallow = model.shallow_bounds();
        model.never = NeverSuggest::parse(&model, &files.never_suggest)?;
        Ok(model)
    }

    pub fn language(&self) -> &str {
        &self.language
    }
    pub fn words(&self) -> usize {
        self.words
    }
    pub(crate) fn alphabet(&self) -> usize {
        self.alphabet
    }
    pub(crate) fn base(&self, code: usize) -> usize {
        self.bases[code]
    }

    fn u8(&self, pos: usize) -> usize {
        self.data[pos] as usize
    }
    fn int(&self, pos: usize) -> usize {
        u32_at(&self.data, pos).map_or(0, |v| v as usize)
    }
    pub(crate) fn apostrophe(&self) -> usize {
        self.code('\'')
    }
    /// The letter code of `c`, 0 when the alphabet lacks it.
    pub(crate) fn code(&self, c: char) -> usize {
        self.codes.get(&c).copied().unwrap_or(0)
    }
    pub(crate) fn character(&self, code: usize) -> char {
        self.chars[code]
    }
    fn start(&self, word: usize) -> usize {
        self.int(self.starts + 4 * word)
    }
    /// The code at `depth` of `word`, or -1 past its end.
    fn byte(&self, word: usize, depth: usize) -> i32 {
        let pos = self.start(word) + depth;
        if pos < self.start(word + 1) {
            self.u8(self.blob + pos) as i32
        } else {
            -1
        }
    }
    pub(crate) fn text(&self, word: usize) -> String {
        (self.start(word)..self.start(word + 1))
            .map(|at| self.chars[self.u8(self.blob + at)])
            .collect()
    }
    /// The word's letter codes into `out`, at most its size; how many
    /// there are. Reads the mapping only.
    pub(crate) fn codes(&self, word: usize, out: &mut [usize]) -> usize {
        let from = self.start(word);
        let n = (self.start(word + 1) - from).min(out.len());
        for (i, o) in out.iter_mut().enumerate().take(n) {
            *o = self.u8(self.blob + from + i);
        }
        n
    }
    /// The words starting with letter `code`: one range of the sorted list.
    pub(crate) fn starting_with(&self, code: usize) -> std::ops::Range<usize> {
        let lo = self.bound(0, self.words, 0, code as i32);
        lo..self.bound(lo, self.words, 0, code as i32 + 1)
    }
    /// -ln P(word) in eighths of a nat.
    pub(crate) fn frequency_cost(&self, word: usize) -> i32 {
        self.u8(self.uni + word) as i32
    }
    /// -ln P(word) in nats, without the backoff.
    pub(crate) fn unigram_cost(&self, word: usize) -> f64 {
        self.frequency_cost(word) as f64 * 0.125
    }
    /// -ln P(word | prev) from the stored pair, in nats; `None` when the
    /// model has no such pair.
    pub(crate) fn pair_cost(&self, prev: i32, word: usize) -> Option<f64> {
        self.pair(prev, word)
            .map(|p| self.u8(self.bi + p) as f64 * 0.125)
    }
    /// -ln P(word | prev) with the unigram backoff (0.92 nats), in nats.
    pub(crate) fn language_cost(&self, prev: i32, word: usize) -> f64 {
        let backoff = 0.92 + self.frequency_cost(word) as f64 * 0.125;
        match self.pair(prev, word) {
            Some(p) => backoff.min(self.u8(self.bi + p) as f64 * 0.125),
            None => backoff,
        }
    }
    // The stored pair's slot.
    fn pair(&self, prev: i32, word: usize) -> Option<usize> {
        if prev < 0 {
            return None;
        }
        let prev = prev as usize;
        let (mut a, end) = (
            self.int(self.rows + 4 * prev),
            self.int(self.rows + 4 * (prev + 1)),
        );
        let mut b = end;
        while a < b {
            let m = (a + b) / 2;
            if self.int(self.seconds + 4 * m) < word {
                a = m + 1;
            } else {
                b = m;
            }
        }
        (a < end && self.int(self.seconds + 4 * a) == word).then_some(a)
    }
    /// -ln P(word | previous) with the unigram backoff, or `None` when the
    /// model lacks the word.
    pub(crate) fn cost(&self, word: &str, previous: Option<&str>) -> Option<f64> {
        let w = self.index(word)?;
        let prev = previous
            .and_then(|p| self.index(p))
            .map_or(-1, |p| p as i32);
        Some(self.language_cost(prev, w))
    }
    pub(crate) fn has_pair(&self, first: &str, second: &str) -> bool {
        match (self.index(first), self.index(second)) {
            (Some(a), Some(b)) => self.pair(a as i32, b).is_some(),
            _ => false,
        }
    }
    fn bound(&self, lo: usize, hi: usize, depth: usize, target: i32) -> usize {
        let (mut a, mut b) = (lo, hi);
        while a < b {
            let m = (a + b) / 2;
            if self.byte(m, depth) < target {
                a = m + 1;
            } else {
                b = m;
            }
        }
        a
    }
    fn bounds(&self, lo: usize, hi: usize, depth: usize) -> Box<[u32]> {
        let mut result = vec![0u32; self.alphabet + 2];
        let mut at = lo;
        for (i, slot) in result.iter_mut().enumerate().skip(1) {
            at = self.bound(at, hi, depth, i as i32);
            *slot = at as u32;
        }
        result.into_boxed_slice()
    }
    // Every prefix range above eight words at depths 0–2, as hex's `shallow`
    // cache fills it.
    fn shallow_bounds(&self) -> HashMap<(usize, usize), Box<[u32]>> {
        let mut out = HashMap::new();
        let mut stack = vec![(0usize, self.words, 0usize)];
        while let Some((lo, hi, depth)) = stack.pop() {
            if depth >= 3 || hi - lo <= 8 {
                continue;
            }
            let b = self.bounds(lo, hi, depth);
            for c in 1..=self.alphabet {
                let (a, e) = (b[c] as usize, b[c + 1] as usize);
                if a < e {
                    stack.push((a, e, depth + 1));
                }
            }
            out.insert((lo, depth), b);
        }
        out
    }

    fn range(&self, prefix: &str) -> Option<(usize, usize)> {
        let (mut a, mut b) = (0, self.words);
        for (i, ch) in prefix.chars().enumerate() {
            let c = self.code(ch) as i32;
            if c == 0 {
                return None;
            }
            a = self.bound(a, b, i, c);
            b = self.bound(a, b, i, c + 1);
            if a == b {
                return None;
            }
        }
        Some((a, b))
    }

    /// The word spelled exactly `word` (lowercase), if the model has it.
    pub(crate) fn index(&self, word: &str) -> Option<usize> {
        let (a, _) = self.range(word)?;
        (self.length(a) == word.chars().count()).then_some(a)
    }
    /// The context index of the word before (hex `TypingModel.context`):
    /// the model's word, a never-suggest phrase starter outside it, or -1.
    pub(crate) fn context(&self, spelling: &str) -> i32 {
        match self.index(spelling) {
            Some(i) => i as i32,
            None => self.never.unknown_start(spelling),
        }
    }

    /// The three likeliest allowed words after `previous`, by their pair
    /// cost (hex `nextWords` without its fill).
    pub(crate) fn next_words(&self, previous: i32, swears: bool) -> Vec<(usize, i32)> {
        if previous < 0 {
            return Vec::new();
        }
        let p = previous as usize;
        let mut best: Vec<usize> = Vec::with_capacity(4);
        for at in self.int(self.rows + 4 * p)..self.int(self.rows + 4 * (p + 1)) {
            if self
                .never
                .blocks(self.int(self.seconds + 4 * at), swears, previous)
            {
                continue;
            }
            let cost = self.u8(self.bi + at);
            match best.iter().position(|&b| self.u8(self.bi + b) > cost) {
                Some(i) => best.insert(i, at),
                None if best.len() < 3 => best.push(at),
                None => {}
            }
            best.truncate(3);
        }
        best.into_iter()
            .map(|at| {
                (
                    self.int(self.seconds + 4 * at),
                    self.u8(self.bi + at) as i32,
                )
            })
            .collect()
    }

    /// The two likeliest words that complete a 1–3 letter `prefix` after
    /// `previous`, by the word pairs with the unigram backoff, at most 8
    /// letters longer (hex `completionsAfter`), with their rank cost in
    /// eighths of a nat.
    pub(crate) fn completions_after(
        &self,
        prefix: &str,
        previous: i32,
        swears: bool,
    ) -> Vec<(usize, i32)> {
        let plen = prefix.chars().count();
        if !(1..=3).contains(&plen) {
            return Vec::new();
        }
        let Some((lo, hi)) = self.range(prefix) else {
            return Vec::new();
        };
        let (mut link, mut end) = (0, 0);
        if previous >= 0 {
            let p = previous as usize;
            link = self.int(self.rows + 4 * p);
            end = self.int(self.rows + 4 * (p + 1));
            let mut upper = end;
            while link < upper {
                let mid = (link + upper) / 2;
                if self.int(self.seconds + 4 * mid) < lo {
                    link = mid + 1;
                } else {
                    upper = mid;
                }
            }
        }
        let context = self.never.restricted_context(previous);
        let mut best = [usize::MAX; 2];
        let mut ranks = [i64::MAX; 2];
        let mut costs = [0i32; 2];
        let mut next = if link < end {
            self.int(self.seconds + 4 * link)
        } else {
            hi
        };
        for i in lo..hi {
            let unigram = self.u8(self.uni + i) as i64;
            let mut cost = unigram + 7; // 0.92 nats of unigram backoff, in eighths of a nat.
            if i == next {
                cost = cost.min(self.u8(self.bi + link) as i64);
                link += 1;
                next = if link < end {
                    self.int(self.seconds + 4 * link)
                } else {
                    hi
                };
            }
            let rank = cost * 256 + unigram;
            if self.length(i) <= plen || self.length(i) > plen + 8 || rank >= ranks[1] {
                continue;
            }
            if self.never.blocks(i, swears, context) {
                continue;
            }
            if rank < ranks[0] {
                best[1] = best[0];
                ranks[1] = ranks[0];
                costs[1] = costs[0];
                best[0] = i;
                ranks[0] = rank;
                costs[0] = cost as i32;
            } else {
                best[1] = i;
                ranks[1] = rank;
                costs[1] = cost as i32;
            }
        }
        (0..2)
            .filter(|&k| best[k] != usize::MAX)
            .map(|k| (best[k], costs[k]))
            .collect()
    }

    /// The three commonest allowed words starting with `prefix` (hex
    /// `completions`; hex's 96-entry prefix cache is left out).
    pub(crate) fn completions(&self, prefix: &str, swears: bool, previous: i32) -> Vec<usize> {
        let context = self.never.restricted_context(previous);
        let Some((lo, hi)) = self.range(prefix) else {
            return Vec::new();
        };
        let mut best: [Option<usize>; 3] = [None; 3];
        for word in lo..hi {
            if self.never.blocks(word, swears, context) {
                continue;
            }
            let f = self.frequency_cost(word);
            for i in 0..best.len() {
                if best[i].is_none_or(|b| f < self.frequency_cost(b)) {
                    for j in (i + 1..best.len()).rev() {
                        best[j] = best[j - 1];
                    }
                    best[i] = Some(word);
                    break;
                }
            }
        }
        best.into_iter().flatten().collect()
    }

    // `<lang>.valid`: newline-delimited lowercase spellings outside the
    // model, sorted by their UTF-8 bytes, each alone (English) or with a tab
    // and its cost in eighths of a nat. -1 when not listed, its cost, or
    // UNCOUNTED.
    fn valid_entry(&self, word: &str) -> i32 {
        let Some(data) = self.valid.as_deref() else {
            return -1;
        };
        let bytes = word.as_bytes();
        let (mut lo, mut hi) = (0usize, data.len());
        while lo < hi {
            let mut at = (lo + hi) / 2;
            while at > lo && data[at - 1] != b'\n' {
                at -= 1;
            }
            let mut end = at;
            while data[end] != b'\n' {
                end += 1;
            }
            let mut key = at;
            while key < end && data[key] != b'\t' {
                key += 1;
            }
            let mut cmp = 0i64;
            for i in 0..bytes.len().min(key - at) {
                cmp = data[at + i] as i64 - bytes[i] as i64;
                if cmp != 0 {
                    break;
                }
            }
            if cmp == 0 {
                cmp = (key - at) as i64 - bytes.len() as i64;
            }
            if cmp == 0 {
                if key == end {
                    return UNCOUNTED;
                }
                let mut cost = 0i32;
                for &d in &data[key + 1..end] {
                    cost = cost.saturating_mul(10).saturating_add(d as i32 - 48);
                }
                return cost;
            }
            if cmp < 0 {
                lo = end + 1;
            } else {
                hi = at;
            }
        }
        -1
    }
    pub(crate) fn valid_literal(&self, word: &str) -> bool {
        self.valid_entry(word) >= 0
    }
    /// What a listed spelling outside the model costs as a word, -ln P with
    /// the model's backoff; `None` when it isn't listed or its list has no
    /// counts (English).
    pub(crate) fn valid_cost(&self, word: &str) -> Option<f64> {
        let e = self.valid_entry(word);
        (0..=255).contains(&e).then_some(0.92 + e as f64 * 0.125)
    }
    /// Whether a spelling outside the model is a real word: the validity
    /// list has it, or the capitals list (a name).
    pub(crate) fn known(&self, word: &str) -> bool {
        self.valid_literal(word) || self.capitals_percent(word) >= 0
    }
    /// The share (50–100) of `word` (lowercase) the books write with a
    /// capital, or -1.
    pub(crate) fn capitals_percent(&self, word: &str) -> i32 {
        let Some(c) = &self.capitals else {
            return -1;
        };
        match c.find(word) {
            Some(value) => value.iter().fold(0i32, |v, &d| {
                v.saturating_mul(10).saturating_add(d as i32 - 48)
            }),
            None => -1,
        }
    }
    pub(crate) fn has_capitals(&self) -> bool {
        self.capitals.is_some()
    }
    /// `word`'s own spelling ("chatgpt" -> "ChatGPT"), if it has one.
    pub(crate) fn spelling(&self, word: &str) -> Option<String> {
        let s = self.spellings.as_ref()?;
        s.find(word)
            .map(|v| String::from_utf8_lossy(v).into_owned())
    }
}

impl Lexicon for TypingModel {
    fn size(&self) -> usize {
        self.words
    }
    fn length(&self, word: usize) -> usize {
        self.start(word + 1) - self.start(word)
    }
    fn child(&self, lo: usize, hi: usize, depth: usize, c: usize) -> Option<(usize, usize)> {
        let c = c as i32;
        if hi - lo == 1 {
            return (self.byte(lo, depth) == c).then_some((lo, hi));
        }
        let (a, b);
        if depth < 3
            && hi - lo > 8
            && let Some(bounds) = self.shallow.get(&(lo, depth))
        {
            a = bounds[c as usize] as usize;
            b = bounds[c as usize + 1] as usize;
        } else {
            a = self.bound(lo, hi, depth, c);
            if a == hi || self.byte(a, depth) != c {
                return None;
            }
            b = self.bound(a + 1, hi, depth, c + 1);
        }
        (a < b).then_some((a, b))
    }
}

/// A sorted `word<TAB>value` list searched in place (hex `Capitals`,
/// `Spellings` and their `find`).
struct Sidecar(Box<[u8]>);

impl Sidecar {
    /// The value bytes of `word`'s line.
    fn find(&self, word: &str) -> Option<&[u8]> {
        let data = &self.0;
        let key = word.as_bytes();
        let (mut lo, mut hi) = (0usize, data.len());
        while lo < hi {
            let mut at = (lo + hi) / 2;
            while at > lo && data[at - 1] != b'\n' {
                at -= 1;
            }
            let mut tab = at;
            while data[tab] != b'\t' && data[tab] != b'\n' {
                tab += 1;
            }
            let mut end = tab;
            while data[end] != b'\n' {
                end += 1;
            }
            let mut cmp = 0i64;
            for i in 0..key.len().min(tab - at) {
                cmp = data[at + i] as i64 - key[i] as i64;
                if cmp != 0 {
                    break;
                }
            }
            if cmp == 0 {
                cmp = (tab - at) as i64 - key.len() as i64;
            }
            if cmp == 0 {
                return Some(if tab < end { &data[tab + 1..end] } else { &[] });
            }
            if cmp < 0 {
                lo = end + 1;
            } else {
                hi = at;
            }
        }
        None
    }
}

const SWEAR: u8 = 1;
const SLUR: u8 = 2;

/// Output flags, not dictionary deletions (hex `NeverSuggest`): words never
/// offered or put in (slurs always, swears unless the user opts in), and
/// exact two-word phrases flagged without banning their words.
pub(crate) struct NeverSuggest {
    word_flags: Vec<u8>,
    spellings: HashMap<String, u8>,
    following: HashMap<i32, Following>,
    unknown_starts: HashMap<String, i32>,
}

#[derive(Default)]
struct Following {
    ids: HashMap<usize, u8>,
    spellings: HashMap<String, u8>,
}

impl NeverSuggest {
    fn empty(words: usize) -> NeverSuggest {
        NeverSuggest {
            word_flags: vec![0; words],
            spellings: HashMap::new(),
            following: HashMap::new(),
            unknown_starts: HashMap::new(),
        }
    }

    fn parse(model: &TypingModel, source: &str) -> Result<NeverSuggest, String> {
        let mut n = NeverSuggest::empty(model.words);
        for line in source.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(language), Some(kind), Some(spelling)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Err(format!("never-suggest.tsv: bad line {line:?}"));
            };
            if language != "*" && language != model.language {
                continue;
            }
            let flag = match kind {
                "swear" => SWEAR,
                "slur" => SLUR,
                other => return Err(format!("never-suggest.tsv: unknown category {other}")),
            };
            match spelling.split_once(' ') {
                None => {
                    n.spellings.insert(spelling.to_string(), flag);
                    if let Some(id) = model.index(spelling) {
                        n.word_flags[id] = flag;
                    }
                }
                Some((start, end)) => {
                    // Flag the exact pair without banning its ordinary words.
                    let id = match model.index(start) {
                        Some(i) => i as i32,
                        None => {
                            let next = -2 - n.unknown_starts.len() as i32;
                            *n.unknown_starts.entry(start.to_string()).or_insert(next)
                        }
                    };
                    let after = n.following.entry(id).or_default();
                    after.spellings.insert(end.to_string(), flag);
                    if let Some(next) = model.index(end) {
                        after.ids.insert(next, flag);
                    }
                }
            }
        }
        Ok(n)
    }

    fn unknown_start(&self, spelling: &str) -> i32 {
        self.unknown_starts.get(spelling).copied().unwrap_or(-1)
    }
    pub(crate) fn restricted_context(&self, previous: i32) -> i32 {
        if self.following.contains_key(&previous) {
            previous
        } else {
            -1
        }
    }
    fn denied(flag: u8, swears: bool) -> bool {
        flag == SLUR || (!swears && flag == SWEAR)
    }
    pub(crate) fn blocks_following(&self, word: usize, swears: bool, previous: i32) -> bool {
        previous != -1
            && Self::denied(
                self.following
                    .get(&previous)
                    .and_then(|f| f.ids.get(&word))
                    .copied()
                    .unwrap_or(0),
                swears,
            )
    }
    pub(crate) fn blocks(&self, word: usize, swears: bool, previous: i32) -> bool {
        Self::denied(self.word_flags[word], swears) || self.blocks_following(word, swears, previous)
    }
    pub(crate) fn blocks_spelling(&self, spelling: &str, swears: bool, previous: i32) -> bool {
        Self::denied(self.spellings.get(spelling).copied().unwrap_or(0), swears)
            || (previous != -1
                && Self::denied(
                    self.following
                        .get(&previous)
                        .and_then(|f| f.spellings.get(spelling))
                        .copied()
                        .unwrap_or(0),
                    swears,
                ))
    }
}
