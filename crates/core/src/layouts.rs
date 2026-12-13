//! Hyvel's built-in layouts, as one screen of data: letters, symbols, more
//! symbols, text editing and the number pad. Every layer shares base's
//! frame: the switch, comma, space, period and Enter in its bottom row, and
//! Shift (or the row's switch) and Backspace beside the row above. A
//! letter's hold menu offers its quick symbol, then its shortcut action,
//! then accents. The split arrangement for a wide screen is the same keys in
//! two thumb halves. Where each character family comes from:
//! `docs/key-alternatives.md`.

use crate::action::Action;
use crate::layout::{Layer, ResolvedKey};

/// The number row (also the keypad's digits): each digit's menu starts with
/// its shifted symbol (US QWERTY) and that symbol's family, then LatinIME's
/// numeric variants of the digit.
const DIGITS: [&str; 10] = [
    "1 ! ¡ ¹ ½ ⅓ ¼ ⅛",
    "2 @ ² ⅔",
    "3 # № ³ ¾ ⅜",
    "4 $ ¢ £ € ¥ ₱ ⁴",
    "5 % ‰ ⅝",
    "6 ^ ↑ ↓ ← →",
    "7 & ⅞",
    "8 * † ‡ ★",
    "9 ( < { [",
    "0 ) > } ] ⁿ ∅",
];

/// A key from its tap and hold menu, separated by spaces.
#[expect(
    clippy::expect_used,
    reason = "built-in data; every layer is resolved in tests"
)]
fn k(spec: &str) -> ResolvedKey {
    let mut parts = spec.split(' ');
    let action = |s: &str| Action::parse(s).expect("built-in key");
    ResolvedKey {
        tap: action(parts.next().unwrap_or_default()),
        tap_shifted: None,
        hold: None,
        label: None,
        width: 1.0,
        alts: parts.map(action).collect(),
        alt_columns: None,
    }
}

fn keys(specs: &[&str]) -> Vec<ResolvedKey> {
    specs.iter().map(|s| k(s)).collect()
}

impl ResolvedKey {
    fn w(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    fn named(mut self, label: &str) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Space: drag sideways to move the cursor; a tap types a space.
    fn cursor(mut self) -> Self {
        self.hold = Some(Action::Cursor);
        self
    }
}

type Rows = Vec<Vec<ResolvedKey>>;

fn digit(d: usize) -> ResolvedKey {
    k(DIGITS[(d + 9) % 10]).w(7.0 / 3.0)
}

fn stock() -> Vec<(&'static str, Rows)> {
    let to = |layer: &str, label: &str| k(&format!("layer:{layer}")).named(label).w(1.5);
    let space = || k("space").cursor().w(4.0);
    let wide = |tap: &str| k(tap).w(1.5);
    let framed = |first: ResolvedKey, middle: &[&str]| {
        [vec![first], keys(middle), vec![wide("backspace")]].concat()
    };
    vec![
        (
            "base",
            vec![
                keys(&[
                    "q %",
                    "w \\",
                    "e | é è ê ë ē",
                    "r =",
                    "t [",
                    "y ] redo",
                    "u < ú û ü ù ū",
                    "i > í î ï ī ì",
                    "o { ó ô ö ò œ ø ō õ",
                    "p } å",
                ]),
                keys(&[
                    "a @ select-all à á â ä æ ã å ā",
                    "s # ß",
                    "d $",
                    "f _",
                    "g &",
                    "h -",
                    "j +",
                    "k ( ö",
                    "l ) ä",
                ]),
                framed(
                    wide("shift"),
                    &[
                        "z * undo",
                        "x \" cut",
                        "c ' copy ç",
                        "v : paste",
                        "b ;",
                        "n ! ñ",
                        // hex's two layouts' symbols for m: Gboard's ? and SwiftKey's /.
                        "m ? /",
                    ],
                ),
                vec![
                    to("sym", "?123"),
                    k(", settings"),
                    k("emoji"),
                    space(),
                    // The period's own … (as on the symbol pages), then
                    // LatinIME's punctuation, in three rows of six.
                    ResolvedKey {
                        alt_columns: Some(6),
                        ..k(". … , ? ! # ) ( / ; ' @ : - \" + % &")
                    },
                    k("enter").w(1.5),
                ],
            ],
        ),
        (
            "sym",
            vec![
                // The letters' top-row quick symbols, in their order; the
                // number row takes this row's place when it is off.
                keys(&[
                    "% ‰",
                    "\\",
                    "|",
                    "= ≠ ≈ ∞",
                    "[",
                    "]",
                    "< ‹ ≤ «",
                    "> › ≥ »",
                    "{",
                    "}",
                ]),
                keys(&[
                    "@",
                    "# №",
                    "$ ¢ £ € ¥ ₱",
                    "_",
                    "&",
                    "- _ – — ·",
                    "+ ±",
                    "( < { [",
                    ") > } ]",
                    "/",
                ]),
                framed(
                    to("sym2", "=\\<"),
                    &[
                        "* † ‡ ★",
                        "\" „ “ ” « »",
                        "' ‚ ‘ ’ ‹ ›",
                        ":",
                        ";",
                        "! ¡",
                        "? ¿ ‽",
                    ],
                ),
                vec![
                    to("base", "ABC"),
                    k(","),
                    k("layer:num").named("123"),
                    space(),
                    k(". …"),
                    wide("enter"),
                ],
            ],
        ),
        (
            "sym2",
            vec![
                keys(&[
                    "~",
                    "`",
                    "|",
                    "• ♪ ♥ ♠ ♦ ♣",
                    "√",
                    "π Π",
                    "÷",
                    "×",
                    "¶ §",
                    "∆",
                ]),
                keys(&[
                    "£",
                    "¢",
                    "€",
                    "¥",
                    "^ ↑ ↓ ← →",
                    "° ′ ″",
                    "= ≠ ≈ ∞",
                    "{",
                    "}",
                    "> › ≥ »",
                ]),
                framed(to("sym", "?123"), &["\\", "©", "®", "™", "℅", "[", "]"]),
                vec![
                    to("base", "ABC"),
                    k(","),
                    k("< ‹ ≤ «"),
                    space(),
                    k(". …"),
                    wide("enter"),
                ],
            ],
        ),
        (
            // Text editing: the toolbar's tool, or (screen readers) space's action.
            "nav",
            vec![
                keys(&["esc", "tab", "home", "up", "end", "page-up", "undo", "redo"]),
                keys(&[
                    "ctrl",
                    "word-left",
                    "left",
                    "down",
                    "right",
                    "word-right",
                    "page-down",
                    "select-word",
                ]),
                framed(
                    wide("shift"),
                    &[
                        "alt",
                        "switch-ime",
                        "select-all",
                        "cut",
                        "copy",
                        "paste",
                        "delete",
                    ],
                ),
                vec![
                    to("base", "abc"),
                    k("settings"),
                    k("emoji"),
                    k("space").w(4.0),
                    k("clipboard"),
                    wide("enter"),
                ],
            ],
        ),
        (
            // The keypad: the digits beside the operators + - * / ( ), the
            // last four on one key. Its first row (brackets, / and : for
            // dates and times) shows only with the number row.
            "num",
            vec![
                keys(&["(", ")", "/", ":"])
                    .into_iter()
                    .map(|k| k.w(2.5))
                    .collect(),
                vec![k("+").w(1.5), digit(1), digit(2), digit(3), wide("%")],
                vec![k("-").w(1.5), digit(4), digit(5), digit(6), wide("=")],
                vec![
                    to("sym", "!?#"),
                    digit(7),
                    digit(8),
                    digit(9),
                    wide("backspace"),
                ],
                vec![
                    to("base", "ABC"),
                    k(","),
                    k("* / ( )").w(4.0 / 3.0),
                    digit(0),
                    k("space").cursor().w(4.0 / 3.0),
                    k("."),
                    wide("enter"),
                ],
            ],
        ),
    ]
}

/// The same keys in two thumb halves: B, Shift and space on both; every
/// layer shares base's bottom row (switch, slot, space, comma | period,
/// space, Backspace, Enter) and the row above starts and ends with Shift or
/// the layer's switch. The keypad keeps 1–9 on the right with 0 below.
#[expect(
    clippy::expect_used,
    reason = "built-in data; every layer is resolved in tests"
)]
fn split(layers: &mut [(&'static str, Rows)]) {
    let stock: Vec<Rows> = layers.iter().map(|(_, rows)| rows.clone()).collect();
    let find = |layer: usize, tap: &str, width: f32| {
        let tap = Action::parse(tap).expect("built-in key");
        stock[layer]
            .iter()
            .flatten()
            .find(|k| k.tap == tap)
            .expect("stock key")
            .clone()
            .w(width)
    };
    let bottom = |layer: usize, slot: &str, left: &str, right: &str| {
        let switch = stock[layer][3][0].clone().w(1.0);
        vec![
            switch,
            find(layer, slot, 1.0),
            find(layer, "space", 3.0),
            find(layer, left, 1.0),
            find(layer, right, 1.0),
            find(layer, "space", 3.0),
            find(layer, "backspace", 1.0),
            find(layer, "enter", 1.0),
        ]
    };
    let mut quote = find(1, "'", 1.0);
    quote.alts.push(Action::Text("ä".into()));
    let base = &mut layers[0].1;
    base[1].push(quote);
    base[2] = [
        "shift", "z", "x", "c", "v", "b", "b", "n", "m", ",", ".", "shift",
    ]
    .map(|t| find(0, t, 1.0))
    .into();
    base[3] = bottom(0, "emoji", ",", ".");
    for (_, rows) in &mut layers[1..4] {
        let row = &mut rows[2];
        row.retain(|k| k.tap != Action::Backspace);
        for key in row.iter_mut() {
            key.width = 1.0;
        }
        row.push(row[0].clone());
    }
    layers[1].1[3] = bottom(1, "layer:num", ",", ".");
    layers[2].1[3] = bottom(2, "<", ",", ".");
    layers[3].1[3] = bottom(3, "emoji", "settings", "clipboard");
    layers[4].1 = vec![
        ["(", ")", "/", ":"].map(|t| k(t).w(3.0)).into(),
        vec![
            find(4, "+", 3.0),
            find(4, "-", 3.0),
            find(4, "1", 2.0),
            find(4, "2", 2.0),
            find(4, "3", 2.0),
        ],
        vec![
            k("* / ( )").w(3.0),
            k("/").w(3.0),
            find(4, "4", 2.0),
            find(4, "5", 2.0),
            find(4, "6", 2.0),
        ],
        vec![
            find(4, "layer:sym", 1.0),
            find(4, "%", 2.5),
            find(4, "=", 2.5),
            find(4, "7", 2.0),
            find(4, "8", 2.0),
            find(4, "9", 2.0),
        ],
        vec![
            find(4, "layer:base", 1.0),
            find(4, "space", 4.0),
            find(4, ",", 1.0),
            find(4, ".", 1.0),
            find(4, "space", 1.0),
            find(4, "0", 2.0),
            find(4, "backspace", 1.0),
            find(4, "enter", 1.0),
        ],
    ];
}

pub const ARRANGEMENTS: [&str; 7] = [
    "qwerty", "qwertz", "azerty", "spanish", "colemak", "workman", "dvorak",
];

/// Move whole keys, including editing actions and accents. Keep the compact
/// and split frames intact. Sources for the rows are in key-alternatives.md.
fn arrange(rows: &mut Rows, name: &str, split: bool) {
    let order = match name {
        "qwertz" => ["qwertzuiop", "asdfghjkl", "yxcvbnm"],
        "azerty" => ["azertyuiop", "qsdfghjklm", "wxcvbn'"],
        "spanish" => ["qwertyuiop", "asdfghjklñ", "zxcvbnm"],
        "colemak" => ["qwfpgjluy;", "arstdhneio", "zxcvbkm"],
        "workman" => ["qdrwbjfup;", "ashtgyneoi", "zxmcvkl"],
        "dvorak" => ["',.pyfgcrl", "aoeuidhtns", "qjkxbmwvz"],
        _ => return,
    };
    let stock = rows.clone();
    let key = |c: char| match c {
        ';' => k("; :"),
        '\'' => k("' \" ’"),
        ',' => k(", <"),
        '.' => k(". >"),
        'ñ' => k("ñ n"),
        _ => stock
            .iter()
            .flatten()
            .find(|k| matches!(&k.tap, Action::Text(s) if s.starts_with(c)))
            .cloned()
            .unwrap_or_else(|| k(&c.to_string())),
    };
    rows[0] = order[0].chars().map(key).collect();
    rows[1] = order[1].chars().map(key).collect();
    if split && rows[1].len() == 9 {
        rows[1].push(stock[1][9].clone());
    }
    let mut bottom: Vec<_> = order[2].chars().map(key).collect();
    if split {
        bottom.insert(5, bottom[4].clone());
    }
    if !split && bottom.len() == 9 {
        // Dvorak keeps Q and Z as taps. Preserve the width of Shift and Backspace.
        for key in &mut bottom {
            key.width = 7.0 / 9.0;
        }
    }
    let end = if split && bottom.len() == 8 {
        9
    } else {
        rows[2].len() - 1
    };
    rows[2].splice(1..end, bottom);
}

/// Only punctuation sequences can become shortcuts. Text never names an
/// action, and a field can't save prose or an arbitrary macro here.
pub fn valid_shortcut(key: &str, text: &str) -> bool {
    let Some((layer, original)) = key.split_once(':') else {
        return false;
    };
    let mut chars = original.chars();
    let Some(c) = chars.next() else {
        return false;
    };
    chars.next().is_none()
        && match layer {
            "base" => c.is_ascii_lowercase() || c == 'ñ',
            "sym" | "sym2" => c.is_ascii_punctuation() || "•√π÷×¶∆£¢€¥°©®™℅".contains(c),
            _ => false,
        }
        && (1..=3).contains(&text.len())
        && text.bytes().all(|c| c.is_ascii_punctuation())
}

fn shortcut_id(layer: &str, key: &ResolvedKey) -> Option<String> {
    let Action::Text(text) = &key.tap else {
        return None;
    };
    let id = format!("{layer}:{text}");
    valid_shortcut(&id, "!").then_some(id)
}

/// Return the same compact rows the keyboard resolves, without user edits.
/// The editor shows the original key alongside each assignment.
pub fn editable(cfg: &crate::config::Config, layer: &str) -> Vec<Vec<(String, String)>> {
    let mut defaults = cfg.clone();
    defaults.shortcuts.clear();
    let Some(page) = configured(&defaults, false)
        .into_iter()
        .find(|l| l.id == layer)
    else {
        return vec![];
    };
    page.rows
        .iter()
        .take(page.rows.len() - 1)
        .filter_map(|row| {
            let keys: Vec<_> = row
                .iter()
                .filter_map(|key| {
                    let id = shortcut_id(layer, key)?;
                    let original = if layer == "base" {
                        key.alts.first()?.label()
                    } else {
                        key.tap.label()
                    };
                    Some((id, original))
                })
                .collect();
            (!keys.is_empty()).then_some(keys)
        })
        .collect()
}

#[cfg(test)]
pub fn layers(number_row: bool, split: bool) -> Vec<Layer> {
    configured(
        &crate::config::Config {
            number_row,
            ..Default::default()
        },
        split,
    )
}

pub fn configured(cfg: &crate::config::Config, split_halves: bool) -> Vec<Layer> {
    let number_row = cfg.number_row;
    let mut layers = stock();
    if split_halves {
        split(&mut layers);
    }
    arrange(&mut layers[0].1, &cfg.arrangement, split_halves);
    let digits = || DIGITS.iter().map(|d| k(d)).collect::<Vec<_>>();
    layers
        .into_iter()
        .map(|(id, mut rows)| {
            let mut source: Vec<Option<usize>> = (0..rows.len()).map(Some).collect();
            match id {
                "base" if number_row => {
                    let mut row = digits();
                    for key in &mut row {
                        key.tap_shifted = key.alts.first().map(Action::label);
                    }
                    rows.insert(0, row);
                    source.insert(0, None);
                }
                "base" => {
                    for (key, d) in rows[0].iter_mut().zip('1'..) {
                        key.alts[0] = Action::Text(if d > '9' { '0' } else { d }.into());
                    }
                }
                "sym" if !number_row => {
                    rows[0] = digits();
                    source[0] = None;
                }
                "sym" | "sym2" | "nav" if number_row => {
                    rows.insert(0, digits());
                    source.insert(0, None);
                }
                "num" if !number_row => {
                    rows.remove(0);
                    source.remove(0);
                }
                _ => {}
            }
            if !cfg.shortcuts.is_empty() && matches!(id, "base" | "sym" | "sym2") {
                let n = rows.len() - 1;
                for key in rows[..n].iter_mut().flatten() {
                    if let Some(slot) = shortcut_id(id, key)
                        && let Some(text) = cfg.shortcuts.get(&slot)
                    {
                        let mut first = Action::Text(text.clone());
                        if id != "base" {
                            if key.tap == first {
                                continue;
                            }
                            std::mem::swap(&mut first, &mut key.tap);
                            key.alts.retain(|k| k != &key.tap);
                        }
                        key.alts.retain(|k| k != &first);
                        key.alts.insert(0, first);
                    }
                }
            }
            Layer {
                id: id.into(),
                rows,
                number_row,
                source_rows: source,
            }
        })
        .collect()
}
