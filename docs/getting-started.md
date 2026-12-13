# Reproducible setup

The supported build host is **Linux x86-64**. Native staging selects that NDK host
toolchain; macOS/Windows builds are not claimed supported by the lockfile.

## Bootstrap

Use **Mise 2026.10.3**, the same release pinned in Actions. Install it using
[Mise's installation guide](https://mise.jdx.dev/getting-started.html), then:

```sh
git clone https://github.com/notes-supply/hyvel.git
cd hyvel
mise trust
mise run setup
mise run setup:android
```

`setup` installs the root pinned Python/Rust tools, explicitly applies host
packages via Mise bootstrap, and fetches the locked Cargo graphs. Host packages
use the distribution's package database and may require sudo. Mise accepts an
already installed package instead of upgrading the workstation on every invocation.

Task-specific tools (JDK, SDK command-line tools, workflow checkers and benchmark
runner) are installed lazily from `mise.lock` when their task is first used.
`setup:android` accepts Google's SDK licences and installs exact platform/build-tools
and NDK package identifiers, plus CMake 3.22.1. `ANDROID_HOME` can point at an existing SDK.

Rust's single version authority is `rust-toolchain.toml`, discovered by Mise.
Gradle's version authority is its wrapper; AGP is pinned in `android/build.gradle`.
The committed Mise lock covers the supported platform, including task tools.
Project-scoped locking does not lock or modify unrelated user-global tools.

The first Android packaging build needs `curl`, `patch` and network access.
`scripts/build-speech.sh` builds both Android ABIs using the pinned
[Hex CMake project](../third_party/hex/README.md) and fetches Whisper
Tiny from Hugging Face. The native archives and weights have pinned
SHA-256 digests. `mise run speech` stages just those outputs. The JVM test
lane needs neither CMake nor speech weights.

## Choose the check

- `mise run check`: Rust tests/lints, JVM tests, workflow/security/link/publication checks.
- `mise run android`: JVM tests, Android lint and the release APK build in one Gradle invocation.
- `mise run perf:compare <full-base-sha>`: same-runner instruction regression gate.
- `mise run docs:api`: local Rust API reference.
- `mise run release`: APK build, using existing local development signing material if present.
- `mise run protocol:update`: regenerate the Rust→Java protocol golden and dataset fixtures after a
  deliberate format change (Rust first, then the JVM tests that read them), then review the
  diff.
- `mise run dataset:demo <out.jsonl>`: build the host native library and export the synthetic
  demo typing session exactly as the phone does (real store, JNI reading view). The JVM test it
  runs is skipped in ordinary lanes, which have no host native library.

Cargo checks run offline after the explicit fetch. Gradle resolves its pinned
dependencies normally and uses the native build cache. No emulator or phone is
started by these tasks.

When changing `hyvel-core` dependencies, refresh the root lock and the
independent locks for `tools/dictgen` and `tools/perf`. Each tool depends
on the core by path and builds with `--locked`. After the dependencies are
available locally, run `mise exec -- cargo metadata --format-version 1 --offline
--manifest-path <path>/Cargo.toml` for each and regenerate the notices with
`mise exec -- python tools/licenses/gen.py`.

## APK signing

A clean checkout builds an **unsigned** release APK. To sign your builds, run
`mise run keystore` once: it creates a development key in `.signing/` (ignored by
Git; never commit it). Every later `mise run android` or `mise run release` signs
with it. Keep that key: Android only installs an update signed by the same key
as the installed app, so a new key means uninstalling first (which deletes the
keyboard's data).

A worktree or second checkout uses the same identity without copying it: set
`HYVEL_SIGNING_PROPERTIES` to the first checkout's `.signing/dev-signing.properties`
(its `storeFile` resolves next to it; a wrong path fails the build). After a
build, `mise run signing:check` confirms the APK carries the upgrade identity
(`HYVEL_UPGRADE_CERT_SHA256`, the signer certificate of your installed build;
it defaults to the maintainer's).

## Installing

Install the APK with `adb install -r android/app/build/outputs/apk/release/app-release.apk`
(or copy it to the phone), then enable Hyvel under Settings › System › Keyboard ›
On-screen keyboard and pick it with the keyboard switcher. The app's own
settings open from its launcher icon. Android 12 (API 31) or newer is required.

## Updating pins

Change the native version authority, refresh `mise lock --platform linux-x64`,
then exercise the relevant Mise lanes in a clean checkout. Initial lock creation
may require temporarily disabling project locking; enable it again before committing.
Avoid `--include-task-tools` on an unscoped workstation-wide install: it also
collects inherited tools. Normal tasks install only their declared tool set.

If an offline Cargo check says a package is missing, run `mise run fetch`.
For benchmarks use `mise run perf:fetch`. Missing SDK packages are repaired by
`mise run setup:android`, not by selecting the newest installed NDK.
