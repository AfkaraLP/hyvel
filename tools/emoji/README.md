# Offline emoji metadata

`gen.py` preserves the 1,923 base emoji and ordering already shipped in
`android/app/src/main/assets/emoji.tsv`, adds 2,030 fully-qualified Unicode tone
sequences, and attaches maintained CLDR English and Swedish names/keywords.
No runtime network lookup, search history, font bundle, or metadata dependency
is needed. Tone variants live under their base rather than in the main grid.

Sources, all under the [Unicode License v3](../../licenses/Unicode-License-v3.txt):

- Existing base list from an earlier Hyvel build's three-column asset, SHA-256
  `c093e2da8d8e84c3c56168fed6a6f06553298364d6228f4766fb9ddbbb78e122`,
  generated from Unicode's `emoji-test.txt`.
  Its old header says Unicode 18.0 and its original generator used the mutable
  `https://unicode.org/Public/emoji/latest/emoji-test.txt` URL. That version is
  an unreleased snapshot as of this repair, not a claim of stable Unicode 18
  support. The existing sequences/names are retained to avoid removing choices.
- [Unicode 17 emoji-test.txt](https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt),
  stable fully-qualified tone sequences. Removing modifiers identifies the
  base; Unicode names associate mixed-tone handshakes, bunny ears and couples
  whose codepoints differ from that base. Generic kiss/couple names omit the
  variant's additional `: person, person` qualifier. We do not
  synthesize Unicode sequences or maintain an alias catalogue.
- [CLDR 48.2](https://cldr.unicode.org/downloads/cldr-48), tag `release-48-2`:
  `common/annotations/{en,sv}.xml` and
  `common/annotationsDerived/{en,sv}.xml`. Only emoji names and search keywords
  are retained. CLDR 49 was still beta on 2026-09-29. All five downloaded files
  have exact SHA-256 pins and public URLs in `gen.py`.

Language coverage: 1,914 of 1,923 bases have CLDR English names and 1,911 have
Swedish names; all 2,030 tone variants have both. The nine newer base entries
fall back to their existing English Unicode names. Three keycaps also fall
back to English in Swedish. Search always accepts both languages; it matches
all query words as case/accent-insensitive word prefixes and ranks exact names
first. It is keyword search, not translation or fuzzy spelling correction.
Variants are selected from a base's choices, not searched as separate results.

Reproduce from the repository root (Python standard library only):

```sh
python3 tools/emoji/gen.py --sources android/app/build/emoji-source --fetch
```

Omit `--fetch` for entirely local generation. `--output PATH` can produce a
comparison file. The enriched asset retains original base columns, so using
it again as the input is deterministic and preserves all base entries. To
rebuild from the old format, pass `--base PATH` to the original three-column
asset (SHA-256 above). The generator verifies upstream hashes before
parsing. Downloaded XML/source files are build inputs, not packaged assets.

The seven tab-separated columns are category, emoji, Unicode name, English
CLDR name, Swedish CLDR name, combined keywords, base emoji. The last field is
`-` for a base row. `EmojiCatalog` parses and normalizes these once off the
UI thread; callers may filter unsupported system-font glyphs once and share
the resulting immutable catalogue. A device's font still determines coverage.

The Unicode permission notice is packaged in
`android/app/src/main/assets/licenses/NOTICES.txt`; its source description is
maintained in `tools/licenses/gen.py`.
