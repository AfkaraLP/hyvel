# CI and releases

## One command surface

Mise owns commands and tool selection; Cargo/Gradle own dependency/build semantics.
Actions adds events, isolated runners, caches, artifacts and repository permissions.

`CI` runs on PRs, main pushes, merge groups and manual dispatches. There are three
independent lanes and one stable required **CI gate**:

- **Rust and repository:** host tests/lints, notices,
  workflow/security/docs/publication checks and Rust API documentation.
- **Android:** JVM tests, lint, native staging and the unsigned release APK,
  in one Gradle invocation.
- **Performance:** fresh same-runner base/candidate instruction comparison.

There are no filename filters that can silently miss a cross-language dependency,
nor redundant branch-push CI on branches that already have PR runs. Concurrency
cancels superseded CI. The gate rejects failed, skipped or cancelled lanes.

## Cache ownership

- Mise caches installations, not application results. Tools and downloads are locked.
  Each lane has its own prefix so concurrent post-job saves cannot race and drop
  another lane's lazily installed tools.
- Rust-cache preserves reusable Cargo registry/build state with separate host,
  native and benchmark keys. First-party compilation remains Cargo's decision.
  Workspace-crate caching is enabled; Cargo still validates its fingerprints.
- Gradle uses its build cache and the official setup action's **basic** open-source
  cache provider; no commercial caching service or extra subscription.
- Only main push runs are configured to save shared caches. PR jobs restore them;
  GitHub also isolates PR cache scope from default-branch writers.
- No recording, key, vocabulary or signing directory is cached.
- APKs are already compressed: artifact upload uses compression level zero.
  Reports expire in 7 days; candidate APK/performance artifacts in 14 days.
- Standard Ubuntu runners are the initial measured baseline. No paid custom runner
  fleet or sticky disk service has been introduced.

Actions are pinned to current upstream release **commit SHAs**; their JavaScript
runtimes were checked (Node 24). Dependency/action upgrades require lane checks
and a deliberate lock update. Follow current upstream releases rather than
treating a SHA as proof an old major remains appropriate.

## Release promotion

The manually dispatched `Release` workflow accepts a CI run ID and existing tag.
Its read-only verify job requires a successful **main push** of this repository's
CI workflow, the exact tagged commit, a live immutable APK artifact and main ancestry.
It hashes the downloaded ZIP against GitHub’s immutable artifact digest, rejects
unexpected ZIP entries, verifies APK structure and creates a digest
manifest. It does not recompile.

Default dispatch is **verification only**. Selecting `publish_draft` promotes
the APK to a **draft prerelease** in the `releases` environment; a maintainer
publishes it by hand. The credentialed job does not execute application source
or build dependencies. It checks the bound manifest and the APK hash before
draft publication.

CI artifacts remain unsigned. For public alpha releases, a maintainer
signs the verified APK offline with the public alpha key. The certificate
SHA-256 fingerprint for build 96 and its updates is
`bcaeeaa36a3d9d416445f11020dd5e091655984360799a39af41d206797c8e7a`.
The private development key signs a separate series of builds. Both use
the same package name, so Android only accepts updates within each series.

Check the signature, ZIP alignment and every APK entry against the verified
payload before publication. Publish the signed APK with `SHA256SUMS` and
`manifest.json`. The manifest identifies the source run, unsigned and
signed APK digests and public signing certificate. Keep all signing keys
outside Git and Actions.

No automatic installation, app-store deployment, GitHub Pages site or
credential upload is part of CI.

## Repository policy

`main` requires the stable CI gate, resolving review discussions, and no force
pushes/deletion. Normal work uses PRs.
