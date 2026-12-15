# Design

Hyvel is a multilingual keyboard for Android phones and foldables.
Keep the typing path small enough to understand and measure.

## Typing

- Use the selected languages for taps and swipes. Preserve the user's words
  across upgrades. Check changes with the [typing gate](typing-gate.md).
- Keep Shift, Backspace, space and Enter in the same frame across layers.
  Draw and hit-test the same rectangles. A hold menu must fit without moving
  the keyboard. See [key alternatives](key-alternatives.md).
- Keep the suggestion strip visible while typing. The toolbar can collapse
  independently to give the editor more height.
- Split wide screens into two thumb halves by default. Keep the cover
  screen full width, even sideways. Let people switch on the toolbar and
  remember their choice. The gap ignores touches except for the half-key
  allowance at each inner edge.

## Settings and data

Build the selected settings section on demand. On wide screens, keep the
overview beside it. Request no personalized learning in the test field.
Keep [clipboard history](clipboard.md), [dictation](dictation.md)
and [typing logs](personal-dataset.md) opt-in. The log export must make
sense to someone with only the exported file.

## Code budget

Build 76 contained 87,978 lines of code. The budget is half that, **43,989**.
Run `mise run loc -- --check` to check the current count. The count excludes
generated data, vendored code and build output. Remove obsolete paths when
their replacements land. Keep tests for user-visible behavior and failures.

The [architecture guide](architecture.md) lists the owner of each decision.
Use the [performance checks](performance.md) for hot paths. Verify touch,
rendering and haptics on the target device.
