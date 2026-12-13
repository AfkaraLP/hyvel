# Documentation

## Use and contribute

- [Set up and run checks](getting-started.md)
- [Contributing](../CONTRIBUTING.md)
- [CI, caches and releases](ci.md)
- [Measure performance](performance.md)
- [Which test protects what](test-map.md)
- [Hold menus and the space bar](key-alternatives.md)
- [Licences and generated notices](licenses.md)

## Understand the system

- [What Hyvel is for, and its code budget](design.md)
- [Architecture and ownership](architecture.md)
- [Rendering decision](decisions/0003-rendering.md)
- [Editing and undo](decisions/0010-editing-pipeline.md)
- [Emoji picker](emoji-picker.md)
- [Dictation: recording, transcripts, recovery and calls](dictation.md)
- [Clipboard, clean links, paste, passwords and autofill](clipboard.md)
- [Personal vocabulary file](vocabulary-format.md)
- [Personal typing dataset: recording, the self-describing export and conversion](personal-dataset.md)
- [Swipe typing: gesture, hex's decoder, threads and accuracy](swipe-typing.md)
- [Auto-correct: the typing core, where it applies and what it may replace](autocorrect.md)
- [Typing models: Hex's HXTM format, the English and Swedish models](typing-models.md)
- [Typing quality gate: held-out sentences, thresholds and the baseline](typing-gate.md)

`mise run docs:api` builds the Rust API reference under `target/doc`.

## Current versus historical

The setup, architecture, CI and performance guides are maintained with source changes.
ADRs (`decisions/`) retain decision rationale and can be superseded by a later
numbered ADR. Figures quoted for a named build describe that build, not the
current checkout.

Documentation stays in repository Markdown: reviewable, searchable, rendered by
GitHub, with current local links checked in CI. Add a guide only when it answers a
distinct contributor task.
