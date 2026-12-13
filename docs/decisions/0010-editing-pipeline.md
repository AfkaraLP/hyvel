# 0010 — One transactional editing pipeline

Status: accepted.

Every keyboard change to the document is a transaction (`session/editing.rs`):
typing commits, auto-corrections, candidate picks, voice, clipboard, emoji,
deletions (grouped) and undo itself. Keyboard-owned undo
replays a transaction only if the editor is the same field instance, the
cursor is exactly where the transaction left it and the mirrored text ends
with what was inserted; any app-side change clears the history. With no
keyboard history, Undo/Redo send Ctrl+Z / Ctrl+Shift+Z to the app.

The mirror cannot see an app replacing our text
with different text of the same length at the same cursor, so every edit
that removes text the keyboard did not just type — undo, redo, reverting an
auto-correction — is a
*guarded* effect (`replace_before {expect, text}`, `replace_selection
{expect, text}`). The adapter reads the bounded text before the cursor (or
the selection) inside the same batch edit and applies the edit only if it
is exactly `expect`; otherwise nothing changes, the session rolls its mirror
back, drops history and reads context once (`guarded_edit_rejected`). This
is one bounded read per destructive keyboard edit, not per key.

Auto-correct and learning judge the whole whitespace-delimited token the
composing word belongs to (so `/cta`, `example.se/hyvel` are protected even
though only the fragment composes), and correction happens only on prose
separators (space, `.,;:!?)]}"'…`), not on `/ @ = -` which usually continue
a path, address or expression.

Context is read lazily: acknowledgements of our own edits need no IPC; only
an external change triggers one bounded `getSurroundingText` (Phase A read
on every selection update, 6–33 ms each). Password fields are never read.
