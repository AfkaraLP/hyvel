# Contributing

Thanks for helping. Start with [setup](docs/getting-started.md) and the
[owner map](docs/architecture.md); [AGENTS.md](AGENTS.md) holds the working
rules for people and coding agents alike.

## Change loop

1. Find the existing owner and its regression tests.
2. Run the focused Mise lane while editing (`mise tasks` lists them).
3. Run `mise run check` before review. Android/native changes also need
   `mise run android`; performance-sensitive changes need
   `mise run perf:compare <base-sha>`; prediction changes need
   `mise run typing:gate`.
4. Keep current documentation next to the change. Record a consequential
   ownership decision under `docs/decisions`.
5. Open a pull request against `main` and let the CI gate finish.

Tests establish behaviour at the owning boundary. A JVM stub is not evidence
of real Android focus, rendering, haptics or lifecycle behaviour; say in the
pull request what you checked on a device.

## What not to commit

Signing material, recordings, personal vocabulary or typing logs, credentials
and anything copied from software whose licence is not an open-source licence.
New code or data from elsewhere needs a compatible licence and an entry in
`tools/licenses/gen.py` (see [licences](docs/licenses.md)).

By contributing you agree that your contribution is licensed under the
project's [MIT licence](LICENSE).

See [CI](docs/ci.md) for cache and publication boundaries and
[performance](docs/performance.md) for interpreting benchmark changes. Report
security problems privately as described in [SECURITY.md](SECURITY.md).
