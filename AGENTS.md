# Working on Hyvel

You own this codebase. When tooling, a test harness or a doc gets in your way,
fix it at its source and record any non-obvious gotcha here or in the guide it
belongs to; a workaround repeated by every later run is a cost you chose to keep.

Read [design](docs/design.md) first: what Hyvel is for and its code budget (half of
build 76). Delete what serves none of its jobs; `mise run loc` measures progress.

Use Mise tasks as entrypoints; Cargo/Gradle own build dependency semantics.
Read [setup](docs/getting-started.md) when installing tools, preparing a clean
checkout or worktree (`mise run fetch` before offline Cargo checks), or signing an APK.
Read [architecture](docs/architecture.md) before changing ownership, JNI, input,
prediction or dictation lifecycle.
Read [personal dataset](docs/personal-dataset.md) when changing anything it records
(gestures, edits, strips, editor lifecycle, privacy transitions): its fail-closed
and redaction rules are part of those owners' contracts. Its acceptance test is a
reader with nothing but the export: `mise run dataset:demo <out>` exports the
synthetic demo session through the real store and JNI reading view; keep
`crates/core/src/dataset/guide.md` true to the format.
Read [swipe typing](docs/swipe-typing.md) when changing pointer phases, the
strip, composing or backspace: a swipe is a pointer phase whose word arrives
later from the swipe worker (hex's decoder over the typing models), and its
tests (`tests/swipe.rs`) drive the host's real motion path with the shipped
models.
Read [auto-correct](docs/autocorrect.md) when changing when a typed word is
replaced: the session decides where (never on a submitting Enter), the typing
core decides what, and `tests/autocorrect.rs` measures both on the shipped
models; keep its floors. Read [typing gate](docs/typing-gate.md) when
changing the predictor or what space does to a word: `mise run typing:gate` types
held-out English and Swedish sentences through the real session and diffs the
result against the committed baseline.
Layouts are built-in data (`crates/core/src/layouts.rs`) and settings are a
small struct with serde defaults (`config.rs`): add a setting only when a person
would change it, make everything else a constant where it is used, and keep
`Config::carry_over` reading only the few old fields it names. Key geometry
follows hex's row table (`layout.rs`); `tests/layouts.rs` and `tests/split.rs`
hold positions, the shared frame across layers, the number row and touches.
Read [hold menus](docs/key-alternatives.md) when changing a key's menu.
Read [performance](docs/performance.md) when changing a hot path or benchmark.
Read [CI](docs/ci.md) when changing workflows, caches or artifact promotion.

Keep portable policy in Rust and Android capabilities in Java. Use coarse JNI
operations and explicit ownership/generation checks. Preserve the current signing
identity for upgrades: a worktree points `HYVEL_SIGNING_PROPERTIES` at the existing
`.signing/dev-signing.properties`, and `mise run signing:check` confirms the APKs.
Never run `mise run keystore` where a key already exists: a different identity
cannot upgrade the installed app. Never copy signing material into the repository.
Keep secrets and personal input outside Git; fixtures are explicit synthetic scripts.
Hold-menu and layout data come only from openly licensed sources (AOSP LatinIME,
hex); record the source in [hold menus](docs/key-alternatives.md) and the
notices (`tools/licenses/gen.py`).

Tests protect observable contracts and realistic failures, not incidental UI
wording, styling, helper calls or data structures. Replace superseded coverage;
adding tests is not itself an improvement. After a deliberate protocol or dataset
format change, `mise run protocol:update` regenerates the cross-language fixtures.

Run the focused owner tests, then the relevant integrated Mise lane once.
Report the exact execution and coverage limits. Rendering/device behaviour needs
real device evidence, not JVM-stub inference.

Historical release reports are evidence at their named source/artifact, not current
instructions. Current guides are indexed in [docs/index.md](docs/index.md).
