//! Hex's typing model format, HXTM v3, as Hex's `build-typing-model.py`
//! (`write_model`) writes it and its Android `TypingModel.kt` reads it
//! (anomalyco/hex, MIT). Little-endian:
//!
//! ```text
//! "HXTM" u32 version=3, u32 words N, u32 pairs B, u32 blob bytes, u32 alphabet size A,
//! char[4] language
//! A x (u32 Unicode scalar, u8 code, u8 base code, u16 0)   codes 1..A by scalar; base is
//!     the unaccented letter's code (é -> e) or the letter's own
//! u32[N+1] word offsets into the blob (words sorted by code bytes), u8[N] word cost,
//! padding to 4, u32[N+1] first pair of each word, u32[B] second words (sorted within
//! each first word), u8[B] pair cost, blob (one code byte per letter)
//! ```
//!
//! Costs are -ln(p) in eighths of a nat, clamped to 255: P(word), and
//! P(second | first). `select` chooses the stored pairs as Hex's writer
//! does; `encode` lays out the bytes; `read` checks a file as the Android
//! reader's constructor does and decodes it.

use std::collections::HashMap;

/// Hex's whole-model budget (`MAX_BYTES`).
pub const MAX_BYTES: usize = 3_600_000;
/// Hex's backoff weight: a word without a stored pair costs its unigram
/// plus -ln 0.4 (0.92 nats, `TypingModel.languageCost`).
pub const BACKOFF: f64 = 0.4;

/// A model's contents: words in file order, their cost bytes, and the
/// stored pairs `(first, second, cost)` sorted by word indices.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub lang: String,
    pub words: Vec<String>,
    pub unigram: Vec<u8>,
    pub pairs: Vec<(u32, u32, u8)>,
}

/// -ln(p) in eighths of a nat, rounded as Python's `round` (half to even).
pub fn cost(p: f64) -> u8 {
    (-p.max(1e-30).ln() * 8.0)
        .round_ties_even()
        .clamp(0.0, 255.0) as u8
}

/// The unaccented letter of `c` as Unicode's canonical decomposition gives
/// it (Python `unicodedata.normalize("NFD", c)[0]`), for the letters the
/// Latin-alphabet models use; any other letter is its own base.
pub fn base(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

fn alphabet(words: &[String]) -> Vec<char> {
    let mut a: Vec<char> = words.iter().flat_map(|w| w.chars()).collect();
    a.sort_unstable();
    a.dedup();
    a
}

/// Words with their probabilities and the pair counts, to the model Hex's
/// writer makes: words sorted by their code bytes, and the pairs that tell
/// the most over the backoff, `count × ln(P(b | a) / (0.4 P(b)))`, positive
/// only, best first, as many as fit in `MAX_BYTES` (5 bytes each).
/// `P(b | a)` is `count / context[a]` (the first word's own count in the
/// corpus the pairs come from); pairs seen fewer than `min_pair` times are
/// not considered.
pub fn select(
    lang: &str,
    words: &HashMap<String, f64>,
    pairs: &HashMap<(String, String), u64>,
    context: &HashMap<String, u64>,
    min_pair: u64,
) -> Model {
    let letters = alphabet(&words.keys().cloned().collect::<Vec<_>>());
    let code: HashMap<char, u8> = letters
        .iter()
        .enumerate()
        .map(|(i, &c)| (c, (i + 1) as u8))
        .collect();
    let enc = |w: &str| -> Vec<u8> { w.chars().map(|c| code[&c]).collect() };
    let mut sorted: Vec<(Vec<u8>, &String)> = words.keys().map(|w| (enc(w), w)).collect();
    sorted.sort();
    let index: HashMap<&str, u32> = sorted
        .iter()
        .enumerate()
        .map(|(i, (_, w))| (w.as_str(), i as u32))
        .collect();
    let n = sorted.len();
    let blob: usize = sorted.iter().map(|(e, _)| e.len()).sum();
    let fixed = 28 + 8 * letters.len() + 4 * (n + 1) + n + 3 + 4 * (n + 1) + blob;
    let budget = MAX_BYTES.saturating_sub(fixed) / 5;
    let mut scored: Vec<(f64, u32, u32, f64)> = Vec::new();
    for ((a, b), &c) in pairs {
        if c < min_pair {
            continue;
        }
        let (Some(&ia), Some(&ib)) = (index.get(a.as_str()), index.get(b.as_str())) else {
            continue;
        };
        let p = c as f64 / context[a] as f64;
        let gain = c as f64 * (p / (BACKOFF * words[b])).ln();
        if gain > 0.0 {
            scored.push((gain, ia, ib, p.min(1.0)));
        }
    }
    // Python's `sort(reverse=True)` on (gain, a, b, p).
    scored.sort_by(|x, y| {
        y.0.total_cmp(&x.0)
            .then(y.1.cmp(&x.1))
            .then(y.2.cmp(&x.2))
            .then(y.3.total_cmp(&x.3))
    });
    scored.truncate(budget);
    let mut kept: Vec<(u32, u32, u8)> =
        scored.iter().map(|&(_, a, b, p)| (a, b, cost(p))).collect();
    kept.sort_unstable();
    Model {
        lang: lang.to_string(),
        words: sorted.iter().map(|(_, w)| (*w).clone()).collect(),
        unigram: sorted.iter().map(|(_, w)| cost(words[*w])).collect(),
        pairs: kept,
    }
}

/// The file's bytes (the words must be in code order, the pairs sorted).
pub fn encode(m: &Model) -> Vec<u8> {
    let letters = alphabet(&m.words);
    let code = |c: char| letters.binary_search(&c).map_or(0, |i| (i + 1) as u8);
    let mut blob = Vec::new();
    let mut offsets = vec![0u32];
    for w in &m.words {
        blob.extend(w.chars().map(code));
        offsets.push(blob.len() as u32);
    }
    let mut rows = vec![0u32; m.words.len() + 1];
    for &(a, _, _) in &m.pairs {
        rows[a as usize + 1] += 1;
    }
    for i in 0..m.words.len() {
        rows[i + 1] += rows[i];
    }
    let mut out = b"HXTM".to_vec();
    for v in [3, m.words.len(), m.pairs.len(), blob.len(), letters.len()] {
        out.extend((v as u32).to_le_bytes());
    }
    let mut lang = m.lang.as_bytes().to_vec();
    lang.resize(4, 0);
    out.extend(lang);
    for &c in &letters {
        out.extend((c as u32).to_le_bytes());
        out.push(code(c));
        let b = code(base(c));
        out.push(if b == 0 { code(c) } else { b });
        out.extend([0, 0]);
    }
    out.extend(offsets.iter().flat_map(|o| o.to_le_bytes()));
    out.extend(&m.unigram);
    out.resize(out.len() + (4 - out.len() % 4) % 4, 0);
    out.extend(rows.iter().flat_map(|r| r.to_le_bytes()));
    out.extend(m.pairs.iter().flat_map(|p| p.1.to_le_bytes()));
    out.extend(m.pairs.iter().map(|p| p.2));
    out.extend(blob);
    out
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, String> {
    d.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| format!("truncated at {at}"))
}

/// Checks `data` as `TypingModel.kt` does on opening it (and that words and
/// each word's pairs are sorted, which its binary searches assume), then
/// decodes it.
pub fn read(data: &[u8], lang: &str) -> Result<Model, String> {
    let int = |at: usize| u32_at(data, at);
    let (n, pairs, blob_len, alpha) = (
        int(8)? as usize,
        int(12)? as usize,
        int(16)? as usize,
        int(20)? as usize,
    );
    if &data[..4] != b"HXTM" || int(4)? != 3 {
        return Err("not HXTM v3".into());
    }
    if !(1..=250_000).contains(&n)
        || pairs > 2_000_000
        || blob_len == 0
        || !(1..=250).contains(&alpha)
    {
        return Err(format!(
            "counts out of range: {n} words, {pairs} pairs, {alpha} letters"
        ));
    }
    let name: String = data[24..28]
        .iter()
        .filter(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    if name != lang {
        return Err(format!("language {name:?}, expected {lang:?}"));
    }
    let starts = 28 + 8 * alpha;
    let uni = starts + 4 * (n + 1);
    let rows = (uni + n + 3) & !3;
    let seconds = rows + 4 * (n + 1);
    let bi = seconds + 4 * pairs;
    let blob = bi + pairs;
    if blob + blob_len != data.len() {
        return Err(format!(
            "{} bytes, layout needs {}",
            data.len(),
            blob + blob_len
        ));
    }
    if int(starts)? != 0
        || int(starts + 4 * n)? as usize != blob_len
        || int(rows)? != 0
        || int(rows + 4 * n)? as usize != pairs
    {
        return Err("offset or row bounds".into());
    }
    let mut chars = vec!['\0'; alpha + 1];
    for i in 0..alpha {
        let p = 28 + 8 * i;
        let (scalar, code, base) = (int(p)?, data[p + 4] as usize, data[p + 5] as usize);
        if !(1..=alpha).contains(&code)
            || !(1..=alpha).contains(&base)
            || !(1..=65535).contains(&scalar)
        {
            return Err(format!("alphabet entry {i}"));
        }
        chars[code] = char::from_u32(scalar).ok_or("scalar")?;
    }
    let mut words = Vec::with_capacity(n);
    let mut last: &[u8] = &[];
    for w in 0..n {
        let (a, b) = (
            int(starts + 4 * w)? as usize,
            int(starts + 4 * (w + 1))? as usize,
        );
        let codes = data.get(blob + a..blob + b).ok_or("word offsets")?;
        if w > 0 && codes <= last {
            return Err(format!("word {w} out of order"));
        }
        if codes.iter().any(|&c| c == 0 || c as usize > alpha) {
            return Err(format!("word {w} has an unknown code"));
        }
        words.push(codes.iter().map(|&c| chars[c as usize]).collect());
        last = codes;
    }
    let mut stored = Vec::with_capacity(pairs);
    for a in 0..n {
        let (from, to) = (
            int(rows + 4 * a)? as usize,
            int(rows + 4 * (a + 1))? as usize,
        );
        if from > to {
            return Err(format!("row {a}"));
        }
        let mut prev = None;
        for k in from..to {
            let b = int(seconds + 4 * k)?;
            if b as usize >= n || prev.is_some_and(|p| p >= b) {
                return Err(format!("pairs of word {a}"));
            }
            prev = Some(b);
            stored.push((a as u32, b, data[bi + k]));
        }
    }
    Ok(Model {
        lang: lang.to_string(),
        words,
        unigram: data[uni..uni + n].to_vec(),
        pairs: stored,
    })
}

/// Checks a `<lang>.valid` list as the reader's lookup assumes it: lines
/// sorted by their UTF-8 bytes, each `word` or `word<TAB>cost` (0–255), a
/// final newline, and no word the model has. Returns the number of words.
pub fn check_valid(text: &str, model: &Model) -> Result<usize, String> {
    if !text.ends_with('\n') {
        return Err("no final newline".into());
    }
    let words: std::collections::HashSet<&str> = model.words.iter().map(String::as_str).collect();
    let mut last = "";
    let mut count = 0;
    for line in text.lines() {
        let (w, c) = line.split_once('\t').unwrap_or((line, ""));
        if !c.is_empty() && c.parse::<u8>().is_err() {
            return Err(format!("cost of {w}"));
        }
        if w.as_bytes() <= last.as_bytes() || words.contains(w) {
            return Err(format!("{w} out of order or in the model"));
        }
        last = w;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/assets/typing")
    }

    fn small() -> Model {
        let words: HashMap<String, f64> = [
            ("jag", 0.02),
            ("har", 0.01),
            ("här", 0.004),
            ("så", 0.006),
            ("ska", 0.003),
            ("é", 1e-7),
        ]
        .into_iter()
        .map(|(w, p)| (w.to_string(), p))
        .collect();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let pairs: HashMap<(String, String), u64> = [
            (pair("jag", "har"), 50),
            (pair("jag", "ska"), 20),
            (pair("har", "så"), 2),
            (pair("så", "här"), 9),
        ]
        .into();
        let context: HashMap<String, u64> = [
            ("jag".to_string(), 100),
            ("har".to_string(), 40),
            ("så".to_string(), 30),
        ]
        .into();
        select("sv", &words, &pairs, &context, 3)
    }

    #[test]
    fn a_model_reads_back_as_written() {
        let m = small();
        // Words in code order: letters by scalar (a < h < k < ä < å < é).
        assert_eq!(m.words, ["har", "här", "jag", "ska", "så", "é"]);
        // The rare pair is below `min_pair`; the rest tell more than the backoff.
        assert_eq!(m.pairs.len(), 3);
        let bytes = encode(&m);
        assert_eq!(read(&bytes, "sv").unwrap(), m);
        let jag = m.words.iter().position(|w| w == "jag").unwrap() as u32;
        let har = m.words.iter().position(|w| w == "har").unwrap() as u32;
        assert!(m.pairs.contains(&(jag, har, cost(0.5))));
        assert_eq!(m.unigram[jag as usize], cost(0.02));
        // å and ä read with a as their base letter, as the decoder expects;
        // é without an e in the alphabet is its own (Hex's `code.get(b, code[c])`).
        let entry = |c: char| {
            (0..m
                .words
                .iter()
                .flat_map(|w| w.chars())
                .collect::<std::collections::BTreeSet<_>>()
                .len())
                .map(|i| 28 + 8 * i)
                .find(|&p| u32_at(&bytes, p).unwrap() == c as u32)
                .map(|p| (bytes[p + 4], bytes[p + 5]))
                .unwrap()
        };
        assert_eq!(entry('å').1, entry('a').0);
        assert_eq!(entry('ä').1, entry('a').0);
        assert_eq!(entry('é').1, entry('é').0);
        assert!(read(&bytes[..bytes.len() - 1], "sv").is_err());
        assert!(read(&bytes, "en").is_err());
    }

    #[test]
    fn costs_round_as_hex_writer_does() {
        assert_eq!(cost(1.0), 0);
        assert_eq!(cost(0.0), 255);
    }

    /// Hex's own English model, decoded and laid out again, is the same
    /// file byte for byte.
    #[test]
    fn hex_english_model_is_rewritten_byte_for_byte() {
        let Ok(bytes) = std::fs::read(assets().join("en.hextm")) else {
            return;
        };
        let m = read(&bytes, "en").unwrap();
        assert!(m.words.len() > 100_000 && m.pairs.len() > 300_000);
        assert!(encode(&m) == bytes, "re-encoded en.hextm differs");
        let valid = std::fs::read_to_string(assets().join("en.valid")).unwrap();
        assert!(check_valid(&valid, &m).unwrap() > 30_000);
    }

    #[test]
    fn shipped_swedish_model_reads() {
        let Ok(bytes) = std::fs::read(assets().join("sv.hextm")) else {
            return;
        };
        let m = read(&bytes, "sv").unwrap();
        assert!(bytes.len() <= MAX_BYTES);
        let has = |w: &str| {
            m.words
                .binary_search_by(|x| x.chars().cmp(w.chars()))
                .is_ok()
        };
        // Swedish words that are English words too stay; the English that
        // Swedish forum text borrows does not (hextm's sv_SE check).
        for w in [
            "jag", "och", "också", "är", "på", "så", "för", "här", "idé", "sin", "hand", "bra",
            "dem",
        ] {
            assert!(has(w), "{w}");
        }
        for w in ["dont", "im", "yes", "can", "know", "here", "you", "with"] {
            assert!(!has(w), "{w}");
        }
        let valid = std::fs::read_to_string(assets().join("sv.valid")).unwrap();
        check_valid(&valid, &m).unwrap();
    }
}
