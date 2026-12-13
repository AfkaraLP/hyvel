# Licences and notices

Hyvel's own code is MIT licensed ([LICENSE](../LICENSE)); every crate declares
`license = "MIT"` and `publish = false`. Third-party code and data keep their
own licences. The inventory of what is in the repository and the APK, with each
source and licence, is [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).

## How the notices stay true

`tools/licenses/gen.py` writes two files from one crate list:

- `android/app/src/main/assets/licenses/NOTICES.txt`: every licence and notice
  text the APK's code and data require (Rust crates' own licence files grouped
  by identical text, hex's MIT licence and SCOWL notice, Unicode License v3,
  the Inter OFL, AndroidX/Kotlin/Guava texts, CC BY
  attributions with the changes made). Settings › About › Third-party notices
  shows it.
- `THIRD_PARTY_NOTICES.md`: the repository's inventory.

`mise run host` runs `gen.py --check`, which fails when either file is stale.
`mise run repo:check` runs `cargo deny check licenses` over the Rust graph
(a permissive SPDX allowlist in `deny.toml`). Neither audits Maven AAR contents
or model and data terms: a change to a Java dependency, a typing model, the
emoji data, the font or the hold-menu characters needs the matching entry in
`gen.py` (and, for Java, `licenses/androidx/SOURCES.txt`) updated by hand.

## Rules for new material

- Ship only material whose licence permits redistribution in an MIT-licensed
  app, with its attribution in `gen.py`. No GPL/AGPL/LGPL code, and no
  non-commercial or source-available terms, in the shipped app.
- Record where data came from (URL, revision or digest) next to the tool that
  builds it, and the changes made, as CC BY requires.
- Do not copy code or data from keyboards whose licence is not an open-source
  licence. Layout facts are taken from AOSP LatinIME (Apache-2.0) and hex
  (MIT), and from xkeyboard-config for Workman and Dvorak. See [hold menus](key-alternatives.md).
- Build-time tools may use other licences when nothing of theirs is shipped:
  `tools/dictgen` uses `spellbook` (MPL-2.0) and LibreOffice's `sv_SE`
  Hunspell dictionary (LGPL-3.0) only to filter spellings while building
  `sv.hextm`. Test-only JUnit 4.13.2 (EPL-1.0) and org.json (public domain)
  are not shipped.

Build the typing models with `tools/dictgen/fetch-data.sh` (pinned inputs) and
`tools/dictgen/build-typing-models.sh` (deterministic); see
[typing models](typing-models.md).
