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

/// The layers to type on: the split arrangement or the compact one, with
/// the number row or without. Without it, the letters' top row holds its
/// digits first and the symbols page shows them in place of its first row.
pub fn layers(number_row: bool, split_halves: bool) -> Vec<Layer> {
    let mut layers = stock();
    if split_halves {
        split(&mut layers);
    }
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
            Layer {
                id: id.into(),
                rows,
                number_row,
                source_rows: source,
            }
        })
        .collect()
}
