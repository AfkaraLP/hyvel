//! Opt-in personal typing dataset: what the keyboard observed (pointer
//! samples, the geometry they were hit-tested against, the gesture's
//! decision, the edits it caused, the suggestions shown and picked) as a
//! versioned record stream for later per-user decoding and layout analysis.
//!
//! Policy lives here and in `session/dataset.rs`; the Android adapter only
//! captures motion axes, stores drained batches and exports them.
//!
//! - Off unless the host configures a run; only ordinary text fields that
//!   are not private record. Becoming private (password field, incognito
//!   request, private mode) discards everything not yet released, including
//!   open gestures and the open word, and writes only a reason-less `pause`.
//! - Records are staged until no gesture and no composing word is open, so
//!   a word typed just before a privacy transition never leaves the session.
//! - Bounded everywhere: samples per gesture, staged records, the outbox
//!   (with loss records); no I/O and no serialization on the typing path.
//! - Never recorded: clipboard contents, dictation, text
//!   read from the app (adopted words, deleted document text, context).

mod card;
mod hex;
mod outbox;
pub mod reading;
mod recorder;
mod schema;

pub use hex::HexExport;
pub use outbox::{OUTBOX_WEIGHT, Outbox, to_jsonl, weight};
pub use reading::Reading;
pub use recorder::{
    GestureRef, MAX_ACTIONS, MAX_SAMPLES, MAX_STAGED, MAX_STAGED_BYTES, Recorded, Recorder,
    Resolved, TouchStart, WordRef,
};
pub use schema::*;

/// The byte index where the last `n` characters of `s` start (0 when it
/// has fewer).
fn tail_start(s: &str, n: usize) -> usize {
    match n {
        0 => s.len(),
        n => s.char_indices().rev().nth(n - 1).map_or(0, |(i, _)| i),
    }
}

/// FNV-1a, 64 bit: a stable content id (not a security property).
pub fn content_id(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Android `MotionEvent` action, masked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionAction {
    Down,
    PointerDown,
    Move,
    Up,
    PointerUp,
    Cancel,
    Other,
}

impl MotionAction {
    pub fn from_android(code: i32) -> MotionAction {
        match code {
            0 => MotionAction::Down,
            1 => MotionAction::Up,
            2 => MotionAction::Move,
            3 => MotionAction::Cancel,
            5 => MotionAction::PointerDown,
            6 => MotionAction::PointerUp,
            _ => MotionAction::Other,
        }
    }

    pub fn event_name(self) -> &'static str {
        match self {
            MotionAction::Down | MotionAction::PointerDown => "down",
            MotionAction::Move => "move",
            MotionAction::Up | MotionAction::PointerUp => "up",
            MotionAction::Cancel => "cancel",
            MotionAction::Other => "other",
        }
    }
}

/// One pointer sample. Axes are `None` when the device does not report them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSample {
    /// Relative to the event's time (history is earlier: negative).
    pub dt_ms: f32,
    pub x: f32,
    pub y: f32,
    pub pressure: Option<f32>,
    pub size: Option<f32>,
    pub touch_major: Option<f32>,
    pub touch_minor: Option<f32>,
    pub tool_major: Option<f32>,
    pub tool_minor: Option<f32>,
    pub orientation: Option<f32>,
    pub tool_type: Option<u8>,
    pub historical: bool,
}

/// One pointer of a motion event: its samples, oldest first; the last one is
/// the event's own (current) position.
#[derive(Clone, Debug, PartialEq)]
pub struct PointerTrack {
    pub id: i32,
    pub samples: Vec<RawSample>,
}

impl PointerTrack {
    pub fn current(&self) -> Option<&RawSample> {
        self.samples.last()
    }
}

/// A whole motion event, as the host passes it in one call.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionInput {
    pub action: MotionAction,
    /// Index into `pointers` of the pointer that went down or up.
    pub action_index: usize,
    pub bounds_gen: u32,
    pub time_ms: u64,
    pub device: Option<i32>,
    pub pointers: Vec<PointerTrack>,
    /// Batched history samples per pointer the host had to leave out (more
    /// than [`MotionInput::MAX_PER_POINTER`]); counted as truncated.
    pub history_dropped: u32,
}

impl MotionInput {
    /// Floats per packed sample: pointer id, dt, x, y, pressure, size,
    /// touch major/minor, tool major/minor, orientation, tool type,
    /// historical flag. NaN: the axis is not reported.
    pub const STRIDE: usize = 13;
    /// Samples per pointer the host may pack in one event.
    pub const MAX_PER_POINTER: usize = 64;

    /// Decode the host's packed event; `None` if the shape is inconsistent.
    /// The host's count of left-out history goes in `history_dropped`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Mirrors the one coarse JNI call: event header fields plus the packed samples"
    )]
    pub fn from_packed(
        action: i32,
        action_index: i32,
        bounds_gen: u32,
        time_ms: u64,
        device: i32,
        packed: &[f32],
        pointers: usize,
        per_pointer: usize,
    ) -> Option<MotionInput> {
        if pointers == 0
            || pointers > 16
            || per_pointer == 0
            || per_pointer > Self::MAX_PER_POINTER
            || packed.len() != pointers * per_pointer * Self::STRIDE
            || action_index < 0
            || action_index as usize >= pointers
        {
            return None;
        }
        let opt = |v: f32| v.is_finite().then_some(v);
        let mut tracks = Vec::with_capacity(pointers);
        for p in 0..pointers {
            let base = p * per_pointer * Self::STRIDE;
            let id = packed[base];
            if !id.is_finite() || id < 0.0 {
                return None;
            }
            let mut samples = Vec::with_capacity(per_pointer);
            for s in 0..per_pointer {
                let f = &packed[base + s * Self::STRIDE..base + (s + 1) * Self::STRIDE];
                if f[0] != id || !f[2].is_finite() || !f[3].is_finite() {
                    return None;
                }
                samples.push(RawSample {
                    dt_ms: opt(f[1]).unwrap_or(0.0),
                    x: f[2],
                    y: f[3],
                    pressure: opt(f[4]),
                    size: opt(f[5]),
                    touch_major: opt(f[6]),
                    touch_minor: opt(f[7]),
                    tool_major: opt(f[8]),
                    tool_minor: opt(f[9]),
                    orientation: opt(f[10]),
                    tool_type: opt(f[11])
                        .filter(|t| (0.0..=255.0).contains(t))
                        .map(|t| t as u8),
                    historical: f[12] != 0.0,
                });
            }
            tracks.push(PointerTrack {
                id: id as i32,
                samples,
            });
        }
        Some(MotionInput {
            action: MotionAction::from_android(action),
            action_index: action_index as usize,
            bounds_gen,
            time_ms,
            device: (device >= 0).then_some(device),
            pointers: tracks,
            history_dropped: 0,
        })
    }
}
