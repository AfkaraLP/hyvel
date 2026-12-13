//! Per-key alternatives (hold menus): one Rust-owned gesture. Each test
//! asserts the exact editing outcome, not only that a menu exists.

use std::collections::HashMap;

use crate::config::Config;
use crate::dataset::{MotionAction, RawSample};
use crate::effect::Effect;
use crate::layout::Bounds;
use crate::session::Session;
use crate::snapshot::{Snapshot, snapshot};

use super::TEXT;

struct H {
    s: Session,
    t: u64,
    at: HashMap<i32, (f32, f32)>,
    /// Timers scheduled and not yet fired or cancelled: token → delay.
    timers: HashMap<u64, u32>,
}

impl H {
    fn new() -> H {
        H::with(Config::default_config())
    }

    fn with(cfg: Config) -> H {
        let mut s = Session::new(cfg);
        let h = s.desired_height(2.5);
        s.set_overlay_above(250);
        s.set_bounds(Bounds {
            width_px: 1028,
            height_px: h,
            density: 2.5,
        });
        super::open(&mut s, TEXT, "");
        H {
            s,
            t: 1000,
            at: HashMap::new(),
            timers: HashMap::new(),
        }
    }

    fn track(&mut self, fx: &[Effect]) {
        for e in fx {
            match e {
                Effect::ScheduleTimer { token, delay_ms } => {
                    self.timers.insert(*token, *delay_ms);
                }
                Effect::CancelTimer { token } => {
                    self.timers.remove(token);
                }
                _ => {}
            }
        }
    }

    fn snap(&self) -> Snapshot {
        snapshot(&self.s)
    }

    fn centre(&self, label: &str) -> (f32, f32) {
        super::centre(&self.s, label)
    }

    fn key_id(&self, label: &str) -> u32 {
        self.snap()
            .keys
            .iter()
            .find(|k| k.label == label)
            .expect("key")
            .id
    }

    fn down(&mut self, pid: i32, label: &str) -> Vec<Effect> {
        let (x, y) = self.centre(label);
        self.at.insert(pid, (x, y));
        self.t += 30;
        let g = self.s.bounds_generation();
        let fx = self.s.pointer_down(pid, x, y, g, self.t);
        self.track(&fx);
        fx
    }

    /// A move at the harness clock, as the host sends it (a timed motion
    /// event: the space drag needs 180 ms before it starts).
    fn move_to(&mut self, pid: i32, x: f32, y: f32) -> Vec<Effect> {
        self.at.insert(pid, (x, y));
        let sample = RawSample {
            x,
            y,
            ..Default::default()
        };
        let fx = self.s.motion(&super::motion(
            &self.s,
            MotionAction::Move,
            pid,
            vec![sample],
            self.t,
            1,
        ));
        self.track(&fx);
        fx
    }

    fn up(&mut self, pid: i32) -> Vec<Effect> {
        let (x, y) = self.at[&pid];
        self.t += 30;
        let fx = self.s.pointer_up(pid, x, y, self.t);
        self.track(&fx);
        fx
    }

    /// Fire every pending timer whose delay is `delay_ms` (the hold menu).
    fn fire(&mut self, delay_ms: u32) -> Vec<Effect> {
        let due: Vec<u64> = self
            .timers
            .iter()
            .filter(|(_, d)| **d == delay_ms)
            .map(|(t, _)| *t)
            .collect();
        let mut out = Vec::new();
        for token in due {
            self.timers.remove(&token);
            self.t += delay_ms as u64;
            let fx = self.s.timer(token, self.t);
            self.track(&fx);
            out.extend(fx);
        }
        out
    }

    fn cell_centre(&self, index: usize) -> (f32, f32) {
        let p = self.snap().popup.expect("menu open");
        let c = &p.cells[index];
        (c.x + c.w / 2.0, c.y + c.h / 2.0)
    }
}

/// Text the editor ends up with from these effects (composition counts).
fn typed(fx: &[Effect]) -> String {
    let mut out = String::new();
    for e in fx {
        match e {
            Effect::SetComposing { text } => out = text.clone(),
            Effect::CommitText { text } => out = text.clone(),
            _ => {}
        }
    }
    out
}

fn has_edits(fx: &[Effect]) -> bool {
    fx.iter().any(Effect::is_edit)
}

const POPUP: u32 = 300;

#[test]
fn shift_types_the_number_rows_symbols_but_caps_lock_keeps_digits() {
    for (digit, symbol) in "1234567890".chars().zip("!@#$%^&*()".chars()) {
        let (digit, symbol) = (digit.to_string(), symbol.to_string());
        let mut h = H::new();
        h.down(0, "Shift");
        h.up(0);
        let mut fx = h.down(0, &symbol);
        fx.extend(h.up(0));
        assert_eq!(typed(&fx), symbol);
        assert!(
            h.snap().keys.iter().any(|k| k.label == digit),
            "one-shot consumed"
        );
        for _ in 0..2 {
            h.down(0, "Shift");
            h.up(0);
        }
        let mut fx = h.down(0, &digit);
        fx.extend(h.up(0));
        assert_eq!(typed(&fx), digit);
    }
}

#[test]
fn hidden_number_row_gives_top_letters_digits_without_losing_accents_or_actions() {
    for (letter, digit) in "qwertyuiop".chars().zip("1234567890".chars()) {
        let mut cfg = Config::default_config();
        cfg.number_row = false;
        let mut h = H::with(cfg);
        let snap = h.snap();
        let key = snap
            .keys
            .iter()
            .find(|k| k.label == letter.to_string())
            .unwrap();
        assert_eq!(key.hint.as_deref(), Some(digit.to_string().as_str()));
        h.down(0, &letter.to_string());
        h.fire(POPUP);
        let menu = h.snap().popup.unwrap();
        assert_eq!(menu.cells[0].label, digit.to_string());
        if letter == 'e' {
            assert!(menu.cells.iter().any(|c| c.label == "é"));
        }
        if letter == 'y' {
            assert!(menu.cells.iter().any(|c| c.icon == Some("redo")));
        }
        if letter == 'p' {
            assert!(menu.cells.iter().any(|c| c.label == "å"));
        }
        assert_eq!(typed(&h.up(0)), digit.to_string());
    }
}

#[test]
fn nordic_right_edge_options_slide_to_the_shown_lowercase_or_uppercase_letter() {
    for number_row in [false, true] {
        for shifted in [false, true] {
            for (letter, lower, upper) in [("p", "å", "Å"), ("k", "ö", "Ö"), ("l", "ä", "Ä")]
            {
                let mut cfg = Config::default_config();
                cfg.number_row = number_row;
                let mut h = H::with(cfg);
                if shifted {
                    h.down(0, "Shift");
                    h.up(0);
                }
                let key = if shifted {
                    letter.to_uppercase()
                } else {
                    letter.into()
                };
                h.down(0, &key);
                h.fire(POPUP);
                let want = if shifted { upper } else { lower };
                let menu = h.snap().popup.unwrap();
                let index = menu.cells.iter().position(|c| c.label == want).unwrap();
                assert_eq!(
                    index, 1,
                    "Nordic choice is adjacent to the existing default"
                );
                let (x, y) = h.cell_centre(index);
                h.move_to(0, x, y);
                assert_eq!(typed(&h.up(0)), want);
            }
        }
    }
}

fn on_digit_layer(id: &str, number_row: bool) -> H {
    let mut cfg = Config::default_config();
    cfg.number_row = number_row;
    let mut h = H::with(cfg);
    if id != "base" {
        h.down(0, "?123");
        h.up(0);
    }
    if id == "sym2" {
        h.down(0, "=\\<");
        h.up(0);
    } else if id == "num" {
        h.down(0, "123");
        h.up(0);
    }
    h
}

#[test]
fn tapping_digits_still_types_digits_and_holding_in_place_types_the_mapped_symbol() {
    for number_row in [false, true] {
        for layer in ["base", "sym", "sym2", "num"] {
            if !number_row && matches!(layer, "base" | "sym2") {
                continue;
            }
            for (digit, symbol) in "1234567890".chars().zip("!@#$%^&*()".chars()) {
                let mut h = on_digit_layer(layer, number_row);
                let mut fx = h.down(0, &digit.to_string());
                fx.extend(h.up(0));
                assert_eq!(typed(&fx), digit.to_string(), "tap {digit} on {layer}");
                let mut h = on_digit_layer(layer, number_row);
                assert!(!has_edits(&h.down(0, &digit.to_string())));
                assert!(!has_edits(&h.fire(POPUP)), "opening the menu must not type");
                let p = h.snap().popup.unwrap();
                assert_eq!(p.cells[0].label, symbol.to_string());
                assert_eq!(p.selected, 0);
                assert_eq!(
                    typed(&h.up(0)),
                    symbol.to_string(),
                    "hold {digit} on {layer}"
                );
            }
        }
    }
}

#[test]
fn sliding_off_a_digit_selects_additional_symbol_family_entries_not_the_digit() {
    for layer in ["base", "sym", "sym2", "num"] {
        for (digit, symbol) in [
            ("1", "¡"),
            ("3", "№"),
            ("4", "€"),
            ("5", "‰"),
            ("6", "↑"),
            ("8", "★"),
            ("9", "["),
            ("0", "]"),
        ] {
            let mut h = on_digit_layer(layer, true);
            h.down(0, digit);
            h.fire(POPUP);
            let p = h.snap().popup.unwrap();
            let index = p.cells.iter().position(|c| c.label == symbol).unwrap();
            let (x, y) = h.cell_centre(index);
            h.move_to(0, x, y);
            assert_eq!(typed(&h.up(0)), symbol, "{digit} → {symbol} on {layer}");
            assert!(h.snap().popup.is_none());
        }
    }
}

#[test]
fn release_before_the_delay_types_the_key_once_and_the_late_timer_is_stale() {
    let mut h = H::new();
    let mut fx = h.down(0, "a");
    assert!(!has_edits(&fx), "nothing typed on press");
    let token = super::deadline(&fx, POPUP);
    fx.extend(h.up(0));
    assert_eq!(typed(&fx), "a");
    assert!(!has_edits(&h.s.timer(token, h.t + 400)));
    assert!(h.snap().popup.is_none());
}

#[test]
fn holding_opens_the_menu_and_release_in_place_commits_the_default_only() {
    let mut h = H::new();
    let a = h.snap().keys.into_iter().find(|k| k.label == "a").unwrap();
    assert_eq!(a.hint.as_deref(), Some("@"), "the hint shows the default");
    h.down(0, "a");
    assert!(!has_edits(&h.fire(POPUP)), "opening types nothing");
    let p = h.snap().popup.expect("open");
    let labels: Vec<_> = p.cells.iter().map(|c| c.label.as_str()).collect();
    // Quick symbol, shortcut action, then LatinIME's English accents.
    assert_eq!(labels, ["@", "all", "à", "á", "â", "ä", "æ", "ã", "å", "ā"]);
    assert_eq!(p.cells[1].icon, Some("select_all"));
    assert_eq!(p.selected, 0, "the default (@) is selected");
    assert_eq!(
        typed(&h.up(0)),
        "@",
        "exactly the default, never the base letter too"
    );
    assert!(h.snap().popup.is_none());
}

#[test]
fn sliding_selects_and_the_release_position_decides() {
    let mut h = H::new();
    h.down(0, "a");
    h.fire(POPUP);
    let (x, y) = h.cell_centre(8); // å
    h.move_to(0, x, y);
    assert_eq!(h.snap().popup.unwrap().selected, 8);
    assert_eq!(typed(&h.up(0)), "å");
    // Lifted over ä with no move events delivered.
    h.down(0, "a");
    h.fire(POPUP);
    let (x, y) = h.cell_centre(5);
    h.at.insert(0, (x, y));
    assert_eq!(typed(&h.up(0)), "åä");
}

#[test]
fn sliding_away_cancels_and_types_nothing() {
    let mut h = H::new();
    h.down(0, "a");
    h.fire(POPUP);
    let snap = h.snap();
    let key = snap.keys.iter().find(|k| k.label == "a").unwrap();
    h.move_to(0, key.x + key.w / 2.0, key.y + key.h * 3.0);
    assert_eq!(h.snap().popup.unwrap().selected, -1);
    let fx = h.up(0);
    assert!(!has_edits(&fx), "cancelled: {fx:?}");
    assert!(h.snap().popup.is_none());
}

#[test]
fn a_second_finger_closes_the_menu_untyped_then_types_its_own_key() {
    let mut h = H::new();
    h.down(0, "a");
    h.fire(POPUP);
    let fx = h.down(1, "s");
    assert!(!has_edits(&fx), "the menu typed nothing");
    assert!(h.snap().popup.is_none());
    assert!(
        !has_edits(&h.up(0)),
        "releasing the first finger types nothing"
    );
    assert_eq!(typed(&h.up(1)), "s");
}

#[test]
fn rollover_before_the_delay_types_both_keys_in_order_and_never_opens() {
    let mut h = H::new();
    let mut fx = h.down(0, "a");
    fx.extend(h.down(1, "s"));
    assert_eq!(typed(&fx), "a", "a typed when s went down");
    assert!(fx.iter().any(|e| matches!(e, Effect::CancelTimer { .. })));
    fx.extend(h.up(0));
    fx.extend(h.up(1));
    assert_eq!(typed(&fx), "as");
    assert!(h.snap().popup.is_none());
}

#[test]
fn shift_shows_and_types_the_shifted_forms_once() {
    let mut h = H::new();
    h.down(9, "Shift");
    h.up(9); // one-shot
    h.down(0, "a");
    h.fire(POPUP);
    let labels: Vec<_> = h
        .snap()
        .popup
        .unwrap()
        .cells
        .iter()
        .map(|c| c.label.clone())
        .collect();
    assert_eq!(labels[5], "Ä");
    let (x, y) = h.cell_centre(5);
    h.move_to(0, x, y);
    assert_eq!(typed(&h.up(0)), "Ä");
    // The one-shot shift was consumed.
    h.down(0, "b");
    let fx = h.up(0);
    assert_eq!(typed(&fx), "Äb");
}

#[test]
fn lifecycle_boundaries_close_the_menu_without_typing() {
    for boundary in 0..6 {
        let mut h = H::new();
        h.down(0, "a");
        h.fire(POPUP);
        assert!(h.snap().popup.is_some());
        let fx = match boundary {
            0 => h.s.cancel_all(),
            1 => h.s.window_hidden(),
            2 => {
                let hgt = h.s.desired_height(2.5);
                h.s.set_bounds(Bounds {
                    width_px: 2000,
                    height_px: hgt,
                    density: 2.5,
                })
            }
            3 => h.s.set_config(Config::default_config()),
            4 => h.s.toolbar_action("text-edit", h.t),
            _ => super::open(&mut h.s, TEXT, ""),
        };
        assert!(h.snap().popup.is_none(), "boundary {boundary}");
        assert!(
            !fx.iter()
                .any(|e| matches!(e, Effect::CommitText { .. } | Effect::SetComposing { .. })),
            "boundary {boundary}: {fx:?}"
        );
        // The finger lifting afterwards types nothing either.
        let (x, y) = h.at[&0];
        let fx = h.s.pointer_up(0, x, y, h.t + 10);
        assert!(!has_edits(&fx), "boundary {boundary}");
    }
}

#[test]
fn accessibility_opens_and_picks_without_holding_still() {
    let mut h = H::new();
    let id = h.key_id("a");
    let snap = h.snap();
    let key = snap.keys.iter().find(|k| k.id == id).unwrap();
    assert!(
        key.actions
            .iter()
            .any(|a| a.id == "alternatives" && a.label.contains("ä"))
    );
    let fx = h.s.open_alternatives(id);
    assert!(!has_edits(&fx));
    let p = h.snap().popup.expect("open");
    assert!(p.accessible);
    // A stale token is ignored.
    assert!(h.s.pick_alternative(p.id + 99, 5, h.t).is_empty());
    assert_eq!(h.s.stats.stale_popup_picks, 1);
    let fx = h.s.pick_alternative(p.id, 5, h.t);
    assert_eq!(typed(&fx), "ä");
    assert!(h.snap().popup.is_none());
    // Picking again from the closed menu is stale.
    assert!(!has_edits(&h.s.pick_alternative(p.id, 5, h.t)));
    // Closing without a pick types nothing.
    h.s.open_alternatives(id);
    assert!(!has_edits(&h.s.close_alternatives()));
    assert!(h.snap().popup.is_none()); // A finger's menu is owned by the finger.
    h.down(0, "a");
    h.fire(POPUP);
    let id = h.snap().popup.unwrap().id;
    assert!(!has_edits(&h.s.pick_alternative(id, 4, h.t)));
}

#[test]
fn text_editing_is_reachable_without_a_nav_key_or_a_gesture() {
    let mut h = H::new();
    let snap = h.snap();
    assert!(
        !snap.keys.iter().any(|k| k.a11y.starts_with("Text editing")),
        "no dedicated navigation key on the letters"
    );
    let space = snap
        .keys
        .iter()
        .find(|k| k.a11y.starts_with("Space"))
        .unwrap();
    assert!(
        space
            .actions
            .iter()
            .any(|a| a.id == "hold" && a.label == "Text editing")
    );
    h.s.activate_hold(space.id, h.t);
    assert_eq!(h.snap().layer, "nav");
    // The toolbar tool toggles it back.
    h.s.toolbar_action("text-edit", h.t);
    assert_eq!(h.snap().layer, "base");
    h.s.toolbar_action("text-edit", h.t);
    assert_eq!(h.snap().layer, "nav");
}

// ---- space drags the cursor ------------------------------------------------
// Distances here are whole key widths, far past any start distance or step,
// so the tests hold whatever the exact drag thresholds are.

fn h_at(cfg: Config, width_px: u32, density: f32, overlay: u32) -> H {
    let mut s = Session::new(cfg);
    let h = s.desired_height(density);
    s.set_overlay_above(overlay);
    s.set_bounds(Bounds {
        width_px,
        height_px: h,
        density,
    });
    super::open(&mut s, TEXT, "");
    H {
        s,
        t: 1000,
        at: HashMap::new(),
        timers: HashMap::new(),
    }
}

#[test]
fn every_entry_of_a_valid_menu_is_inside_the_window_and_reachable() {
    // Keyboard (room above for the strips), the settings preview (none),
    // and a wide split screen.
    for (width, density, overlay) in [
        (411, 1.0, 96),
        (411, 1.0, 0),
        (1028, 2.5, 0),
        (1800, 2.0, 0),
    ] {
        // The period's seventeen punctuation marks.
        let mut h = h_at(Config::default_config(), width, density, overlay);
        let height = h.s.desired_height(density) as f32;
        // The edge keys' menus stay inside too.
        for label in ["a", "p", "1", "0"] {
            h.down(0, label);
            h.fire(POPUP);
            let p = h.snap().popup.expect("menu open");
            assert!(
                p.cells
                    .iter()
                    .all(|c| c.x >= -0.01 && c.x + c.w <= width as f32 + 0.01),
                "{label} at {width}"
            );
            h.s.cancel_all();
            h.at.clear();
        }
        h.down(0, ".");
        h.fire(POPUP);
        let p = h.snap().popup.expect("menu open");
        let marks: Vec<String> = p.cells.iter().map(|c| c.label.clone()).collect();
        assert_eq!(p.cells.len(), 17);
        for (i, c) in p.cells.iter().enumerate() {
            assert!(
                c.x >= -0.01
                    && c.x + c.w <= width as f32 + 0.01
                    && c.y >= -(overlay as f32) - 0.01
                    && c.y + c.h <= height + 0.01,
                "{width}/{overlay}: entry {i} ({}, {}, {}x{}) outside 0..{width} x -{overlay}..{height}",
                c.x,
                c.y,
                c.w,
                c.h
            );
        }
        assert_eq!(
            h.s.desired_height(density) as f32,
            height,
            "opening never resizes"
        );
        // Released in place: the default.
        assert!(typed(&h.up(0)).ends_with('…'));
        // Each entry: slide onto it and lift.
        for (i, want) in marks.iter().enumerate() {
            h.down(0, ".");
            h.fire(POPUP);
            // A deliberate slide (the menu may cover the finger's own
            // spot, where not moving keeps the default): via a far entry.
            let (fx, fy) = h.cell_centre(if i == 16 { 0 } else { 16 });
            h.move_to(0, fx, fy);
            let (x, y) = h.cell_centre(i);
            h.move_to(0, x, y);
            let got = typed(&h.up(0));
            assert!(
                got.ends_with(want.as_str()),
                "{width}/{overlay}: entry {i}: {got:?}"
            );
        }
    }
}
