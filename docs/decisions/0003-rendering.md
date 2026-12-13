# 0003 — Rendering: one Canvas View + standard widgets

Status: validated in Phase A; keep.

The key surface is a single custom `View` drawing the Rust snapshot with
`Canvas`/`Paint`; the candidate strip, notices and settings are standard
widgets. No render loop, no GPU code, no separate UI engine.

Evidence (emulator): 0 frames drawn during 8 s of idle keyboard; draw time
~0.2 ms p50 (outliers ≤ 8 ms on first frames under swiftshader); first draw
within 5–50 ms of `onStartInputView`; correct layout at font scale 1.3,
rotation and fold/unfold (split layout ≥ 600 dp wide). Accessibility works
through virtual nodes (39 per layer) with TalkBack exploration and activation.

A real defect found and fixed: with targetSdk 36 the IME is edge-to-edge;
padding applied only from the insets callback raced the window size and put
the bottom row under the navigation bar after configuration changes. Insets
are now applied during measure, and a device check fails on the old code.

No concrete limitation of Canvas was found. Reopen only for a measured
problem (e.g. animation smoothness on low-end devices).
